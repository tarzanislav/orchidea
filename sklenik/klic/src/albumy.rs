//! **H429 – albumy fotiek, hudby a videí na karte** (vlákno A, 25. 12. 2026; vlastník 4:14–4:26: fotorámik
//! z mobilu, hudba, priečinky, celé štruktúry, mazanie, oddelené systémové priečinky). Spoločné úložisko pre
//! prenos z telefónu alebo PC (`prenos_z_telefonu.rs`), fotorámik (šetrič Album) a LÝRU.
//!
//! ## Umiestnenie (2. oddiel karty – dátový oddiel spúšťacieho disku; **nikdy eMMC X96**)
//!
//! | druh | priečinok | nahrávanie zo stránky | mazanie |
//! |---|---|---|---|
//! | fotky a obrázky | `ORCHIDEA/FOTKY/<album>/…` | áno (JPEG, PNG) | áno |
//! | hudba | `ORCHIDEA/HUDBA/<album>/…` | áno (FLAC, MP3, M4A/AAC, Opus) | áno |
//! | vlastné videá | `ORCHIDEA/VIDEA/<album>/…` | áno (MKV/WebM, MP4/MOV, MPEG-TS) | áno |
//! | stiahnuté filmy (budúce – Kinovňa bez internetu) | `ORCHIDEA/STIAHNUTE/…` | **nie** (vyhradené) | áno |
//!
//! Súbor ide do priečinka **podľa obsahu** ([`druh_podla_obsahu`]), nie podľa toho, odkiaľ ho človek pretiahol.
//! Fotorámik (šetrič Album) číta `ORCHIDEA/FOTKY` **aj** staré `ORCHIDEA/ALBUM` (H89, H241 – nič sa neprenáša);
//! albumy z [`SUBOR_SKRYTYCH`] neukazuje. Predvolený album, keď človek nič nezadá: „Z telefónu“, „Moje skladby“,
//! „Moje videá“ (podľa jazyka TV).
//!
//! ## Mená (vlastník 4:22, rozhodnutie koordinátora)
//!
//! - **Na disku bezpečné meno** ([`bezpecne_meno`]): malé písmená ASCII, číslice, `_` a `-`; diakritika prepísaná
//!   (`Moje najlepšie` → `moje_najlepsie`), iné písma → `_`, najviac [`NAJVIAC_DLZKA_MENA`] bajtov, nikdy `.`/`..`
//!   ani meno začínajúce bodkou, vyhradené mená Windows (`con`, `nul`, `com1` …) dostanú `_`. Pri zhode `_2`, `_3` …
//! - **Pekný názov priečinka** v súbore [`SUBOR_NAZVU`] (`.nazov`) v tom priečinku: jeden riadok UTF-8 bez konca
//!   riadka – pôvodný názov s diakritikou. Chýba → zobrazí sa meno priečinka.
//! - **Pekné mená súborov** v súbore [`SUBOR_NAZVOV`] (`.nazvy`) v každom priečinku, riadok na súbor, polia
//!   oddelené tabulátorom: `meno_na_disku⇥veľkosť_B⇥odtlačok⇥pôvodné_meno⇥titul` (UTF-8, koniec riadka LF;
//!   odtlačok = prvých 16 šestnástkových znakov BLAKE3 obsahu; titul = „Interpret – Názov“ zo značiek skladby,
//!   inak prázdny). Tabulátor a koniec riadka v menách sa nahradia medzerou. Súbor bez riadka sa zobrazí menom
//!   na disku.
//! - Skryté položky (začínajú bodkou: `.nazov`, `.nazvy`, `.kos`, `.prijem`) LÝRA ani šetrič neukazujú.
//!
//! ## Zápis a mazanie
//!
//! - **Atómovo:** dočasný súbor v `ORCHIDEA/.prijem/` → `fsync` → premenovanie na miesto (výpadok prúdu nenechá
//!   polovičný súbor v albume); `.prijem` sa vyprázdni pri ďalšom otvorení ([`priprav`]).
//! - **Voľné miesto:** vždy ostane [`crate::album_sukromne::REZERVA_KARTY`] (512 MB – nastavenia, čierna skrinka,
//!   aktualizácie, H249); kontroluje sa pred prenosom (prehľad) aj pred každým súborom. FAT32 = súbor najviac
//!   4 GiB − 1.
//! - **Mazanie** ([`zmaz`]): len vnútri jedného zo štyroch koreňov, cesta len z bezpečných mien (žiadne `..`,
//!   absolútne cesty, skryté mená), žiadny symbolický odkaz na ceste, po rozlíšení musí cesta ležať v koreni a nesmie
//!   to byť koreň sám; najprv **presun do skrytého `ORCHIDEA/.kos/`** (premenovanie), potom vyprázdnenie koša –
//!   výpadok prúdu nechá najviac plný kôš, ktorý sa vyprázdni pri ďalšom otvorení. Dvojkrokovo: [`suhrn_mazania`]
//!   (čo a koľko – na potvrdenie) a až potom [`zmaz`].
//! - **Súkromie:** do denníka len počty a veľkosti, nikdy mená súborov ani priečinkov.

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Spoločný priečinok na 2. oddiele karty.
pub const ORCHIDEA: &str = "ORCHIDEA";
/// Pekný názov priečinka (UTF-8, jeden riadok).
pub const SUBOR_NAZVU: &str = ".nazov";
/// Pekné mená súborov priečinka (riadky s tabulátormi).
pub const SUBOR_NAZVOV: &str = ".nazvy";
/// Kôš – presun pred zmazaním (`ORCHIDEA/.kos`).
pub const KOS: &str = ".kos";
/// Dočasné súbory prenosu (`ORCHIDEA/.prijem`).
pub const PRIJEM: &str = ".prijem";
/// **Fotorámik:** albumy (bezpečné mená v `ORCHIDEA/FOTKY`, riadok na album), ktoré šetrič Album neukazuje.
pub const SUBOR_SKRYTYCH: &str = ".skryte_vo_fotoramiku";
/// Najdlhšie bezpečné meno (bajty, bez prípony a `_2`).
pub const NAJVIAC_DLZKA_MENA: usize = 64;
/// Najdlhšie pôvodné meno (znaky).
pub const NAJVIAC_POVODNE: usize = 255;
/// Najviac úrovní priečinkov pod zvoleným albumom (album + 6 = 7 ≤ hĺbka šetriča 8).
pub const NAJVIAC_HLBKA: usize = 6;
/// Najväčšia fotka (celá v pamäti – kontrola hlavičky vlastným dekodérom).
pub const NAJVIAC_FOTKA: u64 = 32 << 20;
/// Najväčšia skladba.
pub const NAJVIAC_SKLADBA: u64 = 1 << 30;
/// Najväčšie video – limit FAT32 (4 GiB − 1).
pub const NAJVIAC_VIDEO: u64 = (4 << 30) - 1;
/// Začiatok skladby či videa v pamäti (formát, značky ID3v2 / FLAC aj s obalom).
const ZACIATOK: usize = 4 << 20;
/// Koľko začiatku stačí na rozpoznanie druhu.
pub const NA_ROZPOZNANIE: usize = 64 << 10;
/// Najviac položiek stromu (stránka).
pub const NAJVIAC_V_STROME: usize = 20_000;

/// Druh obsahu = systémový priečinok.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Druh {
    Fotky,
    Hudba,
    Videa,
    /// vyhradené pre stiahnuté filmy (len mazanie)
    Stiahnute,
}

impl Druh {
    pub const VSETKY: [Druh; 4] = [Druh::Fotky, Druh::Hudba, Druh::Videa, Druh::Stiahnute];

    /// Z textu `fotky` / `hudba` / `videa` / `stiahnute`.
    pub fn z_kodu(t: &str) -> Option<Druh> {
        Druh::VSETKY.into_iter().find(|d| d.kod() == t)
    }

    pub fn kod(self) -> &'static str {
        match self {
            Druh::Fotky => "fotky",
            Druh::Hudba => "hudba",
            Druh::Videa => "videa",
            Druh::Stiahnute => "stiahnute",
        }
    }

    /// Koreň na 2. oddiele karty.
    pub fn koren(self) -> &'static str {
        match self {
            Druh::Fotky => "ORCHIDEA/FOTKY",
            Druh::Hudba => "ORCHIDEA/HUDBA",
            Druh::Videa => "ORCHIDEA/VIDEA",
            Druh::Stiahnute => "ORCHIDEA/STIAHNUTE",
        }
    }

    /// Smie sa doň nahrávať zo stránky (Stiahnuté nie).
    pub fn nahravanie(self) -> bool {
        self != Druh::Stiahnute
    }

    /// Najväčší súbor.
    pub fn najviac(self) -> u64 {
        match self {
            Druh::Fotky => NAJVIAC_FOTKA,
            Druh::Hudba => NAJVIAC_SKLADBA,
            Druh::Videa | Druh::Stiahnute => NAJVIAC_VIDEO,
        }
    }

    /// Predvolený album (keď človek nič nezadá).
    pub fn predvoleny(self, j: orchidea_tv::texty::Jazyk) -> &'static str {
        use orchidea_tv::texty::Jazyk;
        match (self, j) {
            (Druh::Fotky, Jazyk::Cs) => "Z telefonu",
            (Druh::Fotky, Jazyk::Sk) => "Z telefónu",
            (Druh::Fotky, Jazyk::En) => "From phone",
            (Druh::Hudba, Jazyk::En) => "My music",
            (Druh::Hudba, _) => "Moje skladby",
            (Druh::Videa, Jazyk::Cs) => "Moje videa",
            (Druh::Videa, Jazyk::Sk) => "Moje videá",
            (Druh::Videa, Jazyk::En) => "My videos",
            (Druh::Stiahnute, Jazyk::Cs) => "Staženo",
            (Druh::Stiahnute, Jazyk::Sk) => "Stiahnuté",
            (Druh::Stiahnute, Jazyk::En) => "Downloads",
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// mená
// ---------------------------------------------------------------------------------------------------------------

/// Prepis znaku s diakritikou (latinka strednej a západnej Európy) na ASCII; `None` = iný znak.
fn prepis(c: char) -> Option<&'static str> {
    Some(match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'č' | 'ć' | 'ç' => "c",
        'ď' | 'đ' => "d",
        'é' | 'è' | 'ê' | 'ë' | 'ě' | 'ē' | 'ę' => "e",
        'í' | 'ì' | 'î' | 'ï' | 'ī' => "i",
        'ĺ' | 'ľ' | 'ł' => "l",
        'ň' | 'ń' | 'ñ' => "n",
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' | 'ø' | 'ō' => "o",
        'œ' => "oe",
        'ŕ' | 'ř' => "r",
        'š' | 'ś' | 'ş' | 'ș' => "s",
        'ß' => "ss",
        'ť' | 'ţ' | 'ț' => "t",
        'ú' | 'ù' | 'û' | 'ü' | 'ů' | 'ű' | 'ū' => "u",
        'ý' | 'ÿ' => "y",
        'ž' | 'ź' | 'ż' => "z",
        'þ' => "th",
        _ => return None,
    })
}

/// Vyhradené mená zariadení Windows (kartu číta aj PC).
fn je_vyhradene(m: &str) -> bool {
    let z = m.split('.').next().unwrap_or(m);
    matches!(z, "con" | "prn" | "aux" | "nul")
        || ((z.starts_with("com") || z.starts_with("lpt"))
            && z.len() == 4
            && z.as_bytes()[3].is_ascii_digit())
}

/// **Bezpečné meno** priečinka alebo súboru (bez prípony): malé ASCII písmená, číslice, `_`, `-`; nikdy prázdne.
pub fn bezpecne_meno(povodne: &str) -> String {
    let mut s = String::new();
    for c in povodne.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if c == '-' {
            s.push('-');
        } else if let Some(p) = prepis(c) {
            s.push_str(p);
        } else {
            s.push('_');
        }
    }
    let mut v = String::new();
    for c in s.chars() {
        if c == '_' && (v.is_empty() || v.ends_with('_')) {
            continue;
        }
        v.push(c);
    }
    let mut v = v.trim_matches(['_', '-']).to_string();
    v.truncate(NAJVIAC_DLZKA_MENA);
    let mut v = v.trim_end_matches(['_', '-']).to_string();
    if v.is_empty() {
        v = "bez_mena".into();
    }
    if je_vyhradene(&v) {
        v.push('_');
    }
    v
}

/// Pôvodné meno na zobrazenie (bez riadiacich znakov; najviac [`NAJVIAC_POVODNE`] znakov).
pub fn ciste_povodne(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(NAJVIAC_POVODNE)
        .collect::<String>()
        .trim()
        .into()
}

/// **Relatívna cesta priečinkov** z telefónu alebo PC (`Interpret/Album`): segmenty oddelené `/`; odmietne prázdny
/// segment, `.`, `..`, `\`, `:`, NUL, absolútnu cestu, viac ako [`NAJVIAC_HLBKA`] úrovní a priveľmi dlhé mená.
pub fn segmenty(rel: &str) -> Option<Vec<String>> {
    if rel.is_empty() {
        return Some(Vec::new());
    }
    if rel.starts_with('/') || rel.contains(['\\', '\0', ':']) {
        return None;
    }
    let v: Vec<&str> = rel.split('/').collect();
    if v.len() > NAJVIAC_HLBKA
        || v.iter()
            .any(|s| s.trim().is_empty() || *s == "." || *s == ".." || s.chars().count() > NAJVIAC_POVODNE)
    {
        return None;
    }
    Some(v.iter().map(|s| ciste_povodne(s)).collect())
}

/// Meno súboru z telefónu (len posledná časť – žiadna cesta) → (kmeň bezpečného mena, pôvodné meno).
pub fn meno_suboru(meno: &str) -> Option<(String, String)> {
    let posledne = meno.rsplit(['/', '\\']).next().unwrap_or("");
    let p = ciste_povodne(posledne);
    if p.is_empty() || p == "." || p == ".." {
        return None;
    }
    let kmen = match p.rsplit_once('.') {
        Some((k, _)) if !k.is_empty() => k,
        _ => p.as_str(),
    };
    Some((bezpecne_meno(kmen), p))
}

/// Skutočný priečinok (nie symbolický odkaz).
fn je_priecinok(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}

fn citaj_nazov(p: &Path) -> Option<String> {
    std::fs::read(p.join(SUBOR_NAZVU)).ok().and_then(|b| String::from_utf8(b).ok()).map(|t| ciste_povodne(&t))
}

/// Pekný názov priečinka (`.nazov`), inak meno na disku.
pub fn nazov_priecinka(p: &Path) -> String {
    match citaj_nazov(p) {
        Some(t) if !t.is_empty() => t,
        _ => p.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// Atómový zápis malého súboru (dočasný vedľa, `fsync`, premenovanie).
fn zapis_atomovo(cesta: &Path, obsah: &[u8]) -> io::Result<()> {
    let mut d = cesta.as_os_str().to_owned();
    d.push(".tmp");
    let docasny = PathBuf::from(d);
    let r = (|| {
        let mut f = std::fs::File::create(&docasny)?;
        f.write_all(obsah)?;
        f.sync_all()?;
        std::fs::rename(&docasny, cesta)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// Podpriečinok s pekným názvom `povodne` v `rodic`, ak už je (rovnaký `.nazov`, alebo bez `.nazov` s menom rovným
/// bezpečnému či pôvodnému menu).
fn existujuci(rodic: &Path, povodne: &str) -> Option<PathBuf> {
    let bezpecne = bezpecne_meno(povodne);
    let mut bez_nazvu = None;
    for e in std::fs::read_dir(rodic).ok()?.flatten() {
        let m = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if m.starts_with('.') || !je_priecinok(&p) {
            continue;
        }
        match citaj_nazov(&p) {
            Some(n) if n == povodne => return Some(p),
            Some(_) => {}
            None if m == bezpecne || m == povodne => bez_nazvu = Some(p),
            None => {}
        }
    }
    bez_nazvu
}

/// **Podpriečinok s pekným názvom `povodne`** v `rodic`: existujúci, inak nový – bezpečné meno, pri zhode `_2` …,
/// a `.nazov`.
pub fn priecinok(rodic: &Path, povodne: &str) -> io::Result<PathBuf> {
    if let Some(p) = existujuci(rodic, povodne) {
        return Ok(p);
    }
    let obsadene: HashSet<String> = std::fs::read_dir(rodic)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    let p = rodic.join(volne_meno(&bezpecne_meno(povodne), "", &obsadene));
    std::fs::create_dir(&p)?;
    zapis_atomovo(&p.join(SUBOR_NAZVU), povodne.as_bytes())?;
    Ok(p)
}

/// Prvé voľné meno `kmen`, `kmen_2`, … (+ `pripona`) – porovnanie bez veľkosti písmen (FAT).
fn volne_meno(kmen: &str, pripona: &str, obsadene: &HashSet<String>) -> String {
    let mut n = 1;
    loop {
        let m = if n == 1 { format!("{kmen}{pripona}") } else { format!("{kmen}_{n}{pripona}") };
        if !obsadene.contains(&m.to_ascii_lowercase()) {
            return m;
        }
        n += 1;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// index mien `.nazvy`
// ---------------------------------------------------------------------------------------------------------------

/// Riadok indexu mien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polozka {
    pub meno: String,
    pub velkost: u64,
    pub odtlacok: String,
    pub povodne: String,
    pub titul: String,
}

/// Index mien priečinka (chýbajúci = prázdny; zlé riadky sa preskočia).
pub fn citaj_index(dir: &Path) -> Vec<Polozka> {
    let Ok(t) = std::fs::read_to_string(dir.join(SUBOR_NAZVOV)) else { return Vec::new() };
    t.lines()
        .filter_map(|r| {
            let mut c = r.split('\t');
            let meno = c.next()?.to_string();
            let velkost = c.next()?.parse().ok()?;
            let odtlacok = c.next()?.to_string();
            let povodne = c.next().unwrap_or("").to_string();
            let titul = c.next().unwrap_or("").to_string();
            (!meno.is_empty()).then_some(Polozka { meno, velkost, odtlacok, povodne, titul })
        })
        .collect()
}

fn bez_tab(t: &str) -> String {
    t.replace(['\t', '\n', '\r'], " ")
}

/// Zapíše index atómovo (prázdny = súbor preč).
pub fn zapis_index(dir: &Path, v: &[Polozka]) -> io::Result<()> {
    if v.is_empty() {
        return match std::fs::remove_file(dir.join(SUBOR_NAZVOV)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let mut t = String::new();
    for p in v {
        t.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\n",
            bez_tab(&p.meno),
            p.velkost,
            bez_tab(&p.odtlacok),
            bez_tab(&p.povodne),
            bez_tab(&p.titul)
        ));
    }
    zapis_atomovo(&dir.join(SUBOR_NAZVOV), t.as_bytes())
}

// ---------------------------------------------------------------------------------------------------------------
// formáty
// ---------------------------------------------------------------------------------------------------------------

/// Prečo sa súbor neprijme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zamietnutie {
    /// fotka HEIC/HEIF/AVIF – vlastný dekodér zatiaľ nie je (stránka ju skúsi previesť na JPEG)
    Heic,
    /// skladba Ogg Vorbis – dekodér zatiaľ nie je
    Vorbis,
    /// iný formát
    Typ,
    /// priveľký súbor
    Velka,
    /// poškodená hlavička
    Poskodena,
    /// málo voľného miesta (rezerva karty)
    Miesto,
    /// fotorámik má už [`crate::setric_album::NAJVIAC_FOTIEK`] fotiek
    PlnyAlbum,
    /// zlá cesta alebo meno
    Cesta,
    /// zápis na kartu zlyhal
    Zapis,
    /// prenos sa prerušil (neúplné telo)
    Prerusene,
}

impl Zamietnutie {
    /// Stav HTTP a kód chyby pre stránku.
    pub fn http(self) -> (u16, &'static str) {
        match self {
            Zamietnutie::Heic => (415, "heic"),
            Zamietnutie::Vorbis => (415, "vorbis"),
            Zamietnutie::Typ => (415, "typ"),
            Zamietnutie::Velka => (413, "velke"),
            Zamietnutie::Poskodena => (422, "poskodena"),
            Zamietnutie::Miesto => (507, "miesto"),
            Zamietnutie::PlnyAlbum => (507, "plny_album"),
            Zamietnutie::Cesta => (400, "cesta"),
            Zamietnutie::Zapis => (500, "zapis"),
            Zamietnutie::Prerusene => (400, "prerusene"),
        }
    }
}

/// Fotka HEIF/AVIF (ISO BMFF `ftyp` so značkou obrázka).
pub fn je_heic(d: &[u8]) -> bool {
    d.len() >= 12
        && &d[4..8] == b"ftyp"
        && matches!(
            &d[8..12],
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis"
        )
}

/// MP4 so zvukom bez obrazu? Značka `M4A `/`M4B `/`M4P `, alebo v začiatku len obsluha `soun` bez `vide`; keď
/// `moov` nie je v začiatku (býva na konci), rozhodne prípona mena (`.m4a`, `.m4b`, `.aac`).
fn mp4_je_zvuk(d: &[u8], meno: &str) -> bool {
    if d.len() >= 12 && matches!(&d[8..12], b"M4A " | b"M4B " | b"M4P ") {
        return true;
    }
    let hlava = &d[..d.len().min(NA_ROZPOZNANIE)];
    let vide = hlava.windows(4).any(|w| w == b"vide");
    let soun = hlava.windows(4).any(|w| w == b"soun");
    if vide || soun {
        return soun && !vide;
    }
    let m = meno.to_ascii_lowercase();
    m.ends_with(".m4a") || m.ends_with(".m4b") || m.ends_with(".aac")
}

/// **Druh a prípona podľa obsahu** (nie prípony – tá môže klamať; len formáty, ktoré vieme vlastnými dekodérmi):
/// fotky JPEG, PNG; hudba FLAC, MP3/MP2 (aj so značkou ID3v2), M4A, AAC v ADTS, Opus v Ogg; videá Matroska/WebM,
/// MP4/MOV, MPEG-TS. HEIC, Ogg Vorbis, WAV a iné = zamietnutie.
pub fn druh_podla_obsahu(d: &[u8], meno: &str) -> Result<(Druh, &'static str), Zamietnutie> {
    use orchidea_media::kontajner::{FormatKontajnera as F, rozpoznaj};
    match orchidea_formaty::rozpoznaj(d) {
        Some(orchidea_formaty::Format::Jpeg) => return Ok((Druh::Fotky, "jpg")),
        Some(orchidea_formaty::Format::Png) => return Ok((Druh::Fotky, "png")),
        _ => {}
    }
    if je_heic(d) {
        return Err(Zamietnutie::Heic);
    }
    if d.starts_with(b"fLaC") {
        return Ok((Druh::Hudba, "flac"));
    }
    // MP3 so značkou ID3v2 na začiatku (syncsafe dĺžka, pätička): rámec za značkou
    if d.starts_with(b"ID3") && d.len() >= 10 {
        let n = d[6..10].iter().fold(0usize, |a, &b| (a << 7) | (b & 0x7F) as usize) + 10;
        let n = if d[5] & 0x10 != 0 { n + 10 } else { n };
        return match d.get(n..) {
            Some(z) if !z.is_empty() && orchidea_media::mpa_subor::je_tok(z) => Ok((Druh::Hudba, "mp3")),
            // značka dlhšia ako začiatok v pamäti (veľký obal) – rámec overí prehrávač
            None | Some([]) => Ok((Druh::Hudba, "mp3")),
            Some(_) => Err(Zamietnutie::Typ),
        };
    }
    if d.starts_with(b"OggS") {
        let hlava = &d[..d.len().min(256)];
        if hlava.windows(8).any(|w| w == b"OpusHead") {
            return Ok((Druh::Hudba, "opus"));
        }
        if hlava.windows(7).any(|w| w == b"\x01vorbis") {
            return Err(Zamietnutie::Vorbis);
        }
        return Err(Zamietnutie::Typ);
    }
    match rozpoznaj(&d[..d.len().min(4096)]) {
        Some(F::Matroska) => {
            let webm = d[..d.len().min(256)].windows(4).any(|w| w == b"webm");
            Ok((Druh::Videa, if webm { "webm" } else { "mkv" }))
        }
        Some(F::WebM) => Ok((Druh::Videa, "webm")),
        Some(F::Mp4) if mp4_je_zvuk(d, meno) => Ok((Druh::Hudba, "m4a")),
        Some(F::Mp4) => Ok((Druh::Videa, "mp4")),
        Some(F::QuickTime) => Ok((Druh::Videa, "mov")),
        Some(F::MpegTs { .. }) => Ok((Druh::Videa, "ts")),
        Some(F::Adts) => Ok((Druh::Hudba, "aac")),
        Some(F::MpegAudio) => Ok((Druh::Hudba, "mp3")),
        _ => Err(Zamietnutie::Typ),
    }
}

/// Titul skladby zo značiek (ID3v2/ID3v1 v MP3, Vorbis comment vo FLAC): „Interpret – Názov“, alebo len názov.
pub fn titul_skladby(zaciatok: &[u8], koniec: Option<&[u8]>) -> String {
    use orchidea_media::znacky;
    let mut z = None;
    if zaciatok.starts_with(b"ID3") {
        z = znacky::id3v2(zaciatok).map(|(z, _)| z);
    } else if zaciatok.starts_with(b"fLaC") {
        // bloky metaúdajov (RFC 9639 §8.1): 1 B posledný+typ, 3 B dĺžka; typ 4 = VORBIS_COMMENT
        let mut i = 4;
        while i + 4 <= zaciatok.len() {
            let typ = zaciatok[i] & 0x7F;
            let posledny = zaciatok[i] & 0x80 != 0;
            let n = u32::from_be_bytes([0, zaciatok[i + 1], zaciatok[i + 2], zaciatok[i + 3]]) as usize;
            let Some(blok) = zaciatok.get(i + 4..i + 4 + n) else { break };
            if typ == 4 {
                z = znacky::vorbis_comment(blok);
                break;
            }
            if posledny {
                break;
            }
            i += 4 + n;
        }
    }
    if z.as_ref().is_none_or(|z| z.hodnota("TITLE").is_none())
        && let Some(k) = koniec
        && k.len() >= 128
        && let Some(v1) = znacky::id3v1(&k[k.len() - 128..])
    {
        z = Some(v1);
    }
    let Some(z) = z else { return String::new() };
    let nazov = z.hodnota("TITLE").map(ciste_povodne).unwrap_or_default();
    let interpret = z.hodnota("ARTIST").map(ciste_povodne).unwrap_or_default();
    match (interpret.is_empty(), nazov.is_empty()) {
        (_, true) => String::new(),
        (true, false) => nazov,
        (false, false) => format!("{interpret} – {nazov}"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// zápis
// ---------------------------------------------------------------------------------------------------------------

/// Výsledok prijatia súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prijatie {
    /// nový súbor (druh, bajty)
    Novy(Druh, u64),
    /// rovnaký obsah už v priečinku bol
    Rovnaky(Druh),
}

impl Prijatie {
    pub fn druh(self) -> Druh {
        match self {
            Prijatie::Novy(d, _) | Prijatie::Rovnaky(d) => d,
        }
    }
}

/// **Pripraví** `<zaklad>/ORCHIDEA` (koreň oddielu): vytvorí štyri systémové priečinky, vyprázdni `.prijem`
/// (nedokončené prenosy po výpadku) a `.kos` (nedokončené mazanie). Vráti počet vyčistených položiek.
pub fn priprav(zaklad: &Path) -> io::Result<usize> {
    for d in Druh::VSETKY {
        std::fs::create_dir_all(zaklad.join(d.koren()))?;
    }
    let mut n = 0;
    for p in [PRIJEM, KOS] {
        let d = zaklad.join(ORCHIDEA).join(p);
        if je_priecinok(&d) {
            for e in std::fs::read_dir(&d)?.flatten() {
                let c = e.path();
                let r = if je_priecinok(&c) { std::fs::remove_dir_all(&c) } else { std::fs::remove_file(&c) };
                if r.is_ok() {
                    n += 1;
                }
            }
        }
    }
    Ok(n)
}

/// Priečinok albumu `album` a podpriečinky `rel` v koreni (vytvorí ich s `.nazov`).
pub fn ciel(koren: &Path, album: &str, rel: &[String]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(koren)?;
    let mut d = priecinok(koren, album)?;
    for s in rel {
        d = priecinok(&d, s)?;
    }
    Ok(d)
}

/// Existujúci priečinok podľa pekných názvov (bez vytvárania) – prehľad pred prenosom.
pub fn najdi(koren: &Path, album: &str, rel: &[String]) -> Option<PathBuf> {
    let mut d = koren.to_path_buf();
    for s in std::iter::once(album).chain(rel.iter().map(String::as_str)) {
        d = existujuci(&d, s)?;
    }
    Some(d)
}

/// Už je v priečinku súbor s pôvodným menom `povodne` a veľkosťou `velkost`? (preskočenie pri pokračovaní)
pub fn uz_je(dir: &Path, povodne: &str, velkost: u64) -> bool {
    citaj_index(dir).iter().any(|p| {
        p.povodne == povodne
            && p.velkost == velkost
            && std::fs::symlink_metadata(dir.join(&p.meno)).is_ok_and(|m| m.is_file() && m.len() == velkost)
    })
}

/// Kam prijať súbor (album a podpriečinky) a obmedzenia.
#[derive(Debug, Clone)]
pub struct Ciel<'a> {
    /// pekný názov albumu; prázdny = predvolený podľa druhu
    pub album: &'a str,
    pub rel: &'a [String],
    pub jazyk: orchidea_tv::texty::Jazyk,
    /// voľné bajty na oddiele (`None` = nevedno)
    pub volne: Option<u64>,
    /// koľko fotiek má fotorámik (FOTKY + ALBUM)
    pub fotiek: usize,
}

/// **Prijme jeden súbor** do `<zaklad>/ORCHIDEA/<DRUH>/<album>/<rel>/`: telo `citaj` dĺžky `dlzka` sa zapisuje po
/// kúskoch do `ORCHIDEA/.prijem/` (fotka celá v pamäti, inak len začiatok), druh a prípona podľa obsahu
/// ([`druh_podla_obsahu`] – po prvých [`NA_ROZPOZNANIE`] bajtoch, zlý súbor sa ďalej nečíta), rovnaký obsah
/// v priečinku = [`Prijatie::Rovnaky`], inak bezpečné meno a premenovanie na miesto.
pub fn prijmi(
    zaklad: &Path,
    c: &Ciel,
    meno: &str,
    citaj: &mut dyn Read,
    dlzka: u64,
) -> Result<Prijatie, Zamietnutie> {
    let (kmen, povodne) = meno_suboru(meno).ok_or(Zamietnutie::Cesta)?;
    if dlzka > NAJVIAC_VIDEO {
        return Err(Zamietnutie::Velka);
    }
    if dlzka == 0 {
        return Err(Zamietnutie::Typ);
    }
    if c.volne.is_some_and(|v| v < crate::album_sukromne::REZERVA_KARTY.saturating_add(dlzka)) {
        return Err(Zamietnutie::Miesto);
    }
    let prijem = zaklad.join(ORCHIDEA).join(PRIJEM);
    std::fs::create_dir_all(&prijem).map_err(|_| Zamietnutie::Zapis)?;
    let docasny = prijem.join(format!("{}.{}", std::process::id(), cas_ns()));
    let r = prijmi_do(zaklad, &docasny, c, &kmen, &povodne, citaj, dlzka);
    if !matches!(r, Ok(Prijatie::Novy(..))) {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

fn cas_ns() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos())
}

fn prijmi_do(
    zaklad: &Path,
    docasny: &Path,
    c: &Ciel,
    kmen: &str,
    povodne: &str,
    citaj: &mut dyn Read,
    dlzka: u64,
) -> Result<Prijatie, Zamietnutie> {
    let mut f = std::fs::File::create(docasny).map_err(|_| Zamietnutie::Zapis)?;
    let mut hasovac = orchidea_jadro::odtlacok::Hasovac::novy();
    // do rozpoznania sa drží začiatok; fotka potom celá, ostatné len [`ZACIATOK`]
    let mut drz = ZACIATOK.min(dlzka as usize);
    let mut zaciatok: Vec<u8> = Vec::with_capacity(NA_ROZPOZNANIE.min(dlzka as usize));
    let mut koniec = [0u8; 128];
    let mut kus = vec![0u8; 64 << 10];
    let mut prijate = 0u64;
    let mut druh: Option<(Druh, &'static str)> = None;
    while prijate < dlzka {
        let chce = ((dlzka - prijate) as usize).min(kus.len());
        let n = match citaj.read(&mut kus[..chce]) {
            Ok(0) => return Err(Zamietnutie::Prerusene),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Zamietnutie::Prerusene),
        };
        let d = &kus[..n];
        hasovac.pridaj(d);
        if zaciatok.len() < drz {
            zaciatok.extend_from_slice(&d[..(drz - zaciatok.len()).min(n)]);
        }
        if n >= 128 {
            koniec.copy_from_slice(&d[n - 128..]);
        } else {
            koniec.rotate_left(n);
            koniec[128 - n..].copy_from_slice(d);
        }
        prijate += n as u64;
        if druh.is_none() && (zaciatok.len() >= NA_ROZPOZNANIE || prijate == dlzka) {
            let (dr, p) = druh_podla_obsahu(&zaciatok, povodne)?;
            if dlzka > dr.najviac() {
                return Err(Zamietnutie::Velka);
            }
            if dr == Druh::Fotky {
                if c.fotiek >= crate::setric_album::NAJVIAC_FOTIEK {
                    return Err(Zamietnutie::PlnyAlbum);
                }
                drz = dlzka as usize;
            }
            druh = Some((dr, p));
        }
        f.write_all(d).map_err(|e| {
            if e.raw_os_error() == Some(28) { Zamietnutie::Miesto } else { Zamietnutie::Zapis }
        })?;
    }
    let (druh, pripona) = druh.ok_or(Zamietnutie::Typ)?;
    let titul = match druh {
        Druh::Fotky => {
            crate::album_sukromne::over_fotku(&zaciatok).map_err(|o| match o {
                crate::album_sukromne::Odmietnutie::Iny => Zamietnutie::Typ,
                crate::album_sukromne::Odmietnutie::Velka => Zamietnutie::Velka,
                crate::album_sukromne::Odmietnutie::Poskodena => Zamietnutie::Poskodena,
            })?;
            String::new()
        }
        Druh::Hudba => titul_skladby(&zaciatok, Some(&koniec)),
        _ => String::new(),
    };
    let album = if c.album.trim().is_empty() { druh.predvoleny(c.jazyk) } else { c.album.trim() };
    let dir = ciel(&zaklad.join(druh.koren()), album, c.rel).map_err(|_| Zamietnutie::Zapis)?;
    let odtlacok = hasovac.dokonci().sestnastkovo()[..16].to_string();
    let mut index = citaj_index(&dir);
    if index.iter().any(|p| {
        p.odtlacok == odtlacok
            && std::fs::symlink_metadata(dir.join(&p.meno)).is_ok_and(|m| m.is_file() && m.len() == dlzka)
    }) {
        return Ok(Prijatie::Rovnaky(druh));
    }
    f.sync_all().map_err(|_| Zamietnutie::Zapis)?;
    drop(f);
    let mut obsadene: HashSet<String> = std::fs::read_dir(&dir)
        .map_err(|_| Zamietnutie::Zapis)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    obsadene.extend(index.iter().map(|p| p.meno.to_ascii_lowercase()));
    let meno = volne_meno(kmen, &format!(".{pripona}"), &obsadene);
    std::fs::rename(docasny, dir.join(&meno)).map_err(|_| Zamietnutie::Zapis)?;
    index.push(Polozka { meno, velkost: dlzka, odtlacok, povodne: povodne.to_string(), titul });
    // index je len pekné meno – súbor už v albume je, chyba indexu ho nezruší
    let _ = zapis_index(&dir, &index);
    Ok(Prijatie::Novy(druh, dlzka))
}

// ---------------------------------------------------------------------------------------------------------------
// strom a mazanie
// ---------------------------------------------------------------------------------------------------------------

/// Položka stromu (stránka, LÝRA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UzolStromu {
    /// cesta z bezpečných mien od koreňa druhu (`moje_najlepsie/kapela`)
    pub cesta: String,
    /// pekný názov
    pub nazov: String,
    pub priecinok: bool,
    /// hĺbka (0 = album)
    pub hlbka: usize,
    /// súbory a bajty (priečinok: spolu s podpriečinkami)
    pub suborov: u64,
    pub bajtov: u64,
}

/// **Strom** koreňa druhu (do hĺbky v poradí – priečinky skôr, potom mená; najviac [`NAJVIAC_V_STROME`] položiek);
/// skryté položky a odkazy nie.
pub fn strom(koren: &Path) -> Vec<UzolStromu> {
    let mut v = Vec::new();
    strom_v(koren, "", 0, &mut v);
    v
}

fn strom_v(dir: &Path, cesta: &str, hlbka: usize, v: &mut Vec<UzolStromu>) -> (u64, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return (0, 0) };
    let mut polozky: Vec<(String, bool, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.file_name().to_string_lossy().into_owned();
            let md = std::fs::symlink_metadata(e.path()).ok()?;
            (!m.starts_with('.') && (md.is_dir() || md.is_file())).then(|| (m, md.is_dir(), md.len()))
        })
        .collect();
    polozky.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let index = citaj_index(dir);
    let (mut suborov, mut bajtov) = (0u64, 0u64);
    for (m, je_dir, dlzka) in polozky {
        let c = if cesta.is_empty() { m.clone() } else { format!("{cesta}/{m}") };
        if je_dir {
            if hlbka > crate::setric_album::NAJVIAC_HLBKA {
                continue;
            }
            let i = v.len();
            if i < NAJVIAC_V_STROME {
                v.push(UzolStromu {
                    cesta: c.clone(),
                    nazov: nazov_priecinka(&dir.join(&m)),
                    priecinok: true,
                    hlbka,
                    suborov: 0,
                    bajtov: 0,
                });
            }
            let (s, b) = strom_v(&dir.join(&m), &c, hlbka + 1, v);
            if let Some(u) = v.get_mut(i).filter(|u| u.cesta == c) {
                u.suborov = s;
                u.bajtov = b;
            }
            suborov += s;
            bajtov += b;
        } else {
            suborov += 1;
            bajtov += dlzka;
            if v.len() < NAJVIAC_V_STROME {
                let nazov = index
                    .iter()
                    .find(|p| p.meno == m)
                    .map(|p| if p.titul.is_empty() { p.povodne.clone() } else { p.titul.clone() })
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| m.clone());
                v.push(UzolStromu { cesta: c, nazov, priecinok: false, hlbka, suborov: 1, bajtov: dlzka });
            }
        }
    }
    (suborov, bajtov)
}

/// **Cesta na mazanie** vnútri koreňa: len bezpečné segmenty (nie prázdne, `.`, `..`, skryté, s `\`), žiadny
/// symbolický odkaz na ceste, po rozlíšení (`canonicalize`) v koreni a nie koreň sám.
pub fn cesta_v_koreni(koren: &Path, cesta: &str) -> Option<PathBuf> {
    if cesta.is_empty() || cesta.starts_with('/') || cesta.contains(['\\', '\0', ':']) {
        return None;
    }
    let mut p = koren.to_path_buf();
    for s in cesta.split('/') {
        if s.is_empty() || s.starts_with('.') || s.len() > NAJVIAC_POVODNE {
            return None;
        }
        p.push(s);
        if std::fs::symlink_metadata(&p).ok()?.file_type().is_symlink() {
            return None;
        }
    }
    let k = std::fs::canonicalize(koren).ok()?;
    let c = std::fs::canonicalize(&p).ok()?;
    (c.starts_with(&k) && c != k).then_some(p)
}

/// Súhrn mazania – čo a koľko (na potvrdenie).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuhrnMazania {
    pub priecinkov: u64,
    pub suborov: u64,
    pub bajtov: u64,
    /// pekné názvy označených položiek (len na stránku a TV, nikdy do denníka)
    pub nazvy: Vec<String>,
}

fn spocitaj(p: &Path) -> (u64, u64, u64) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return (0, 0, 0) };
    if !m.is_dir() {
        return (0, u64::from(m.is_file()), m.len());
    }
    let (mut d, mut s, mut b) = (1, 0, 0);
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let (x, y, z) = spocitaj(&e.path());
        d += x;
        s += y;
        b += z;
    }
    (d, s, b)
}

/// **Súhrn** pred mazaním `cesty` (cesty z bezpečných mien v koreni); zlá cesta = `None` (nič sa nezmaže).
pub fn suhrn_mazania(koren: &Path, cesty: &[String]) -> Option<SuhrnMazania> {
    if cesty.is_empty() {
        return None;
    }
    let mut s = SuhrnMazania::default();
    for c in cesty {
        let p = cesta_v_koreni(koren, c)?;
        let (d, n, b) = spocitaj(&p);
        s.priecinkov += d;
        s.suborov += n;
        s.bajtov += b;
        let nazov = if je_priecinok(&p) {
            nazov_priecinka(&p)
        } else {
            let meno = p.file_name()?.to_string_lossy().into_owned();
            p.parent()
                .map(citaj_index)
                .and_then(|i| i.into_iter().find(|x| x.meno == meno))
                .map(|x| if x.titul.is_empty() { x.povodne } else { x.titul })
                .filter(|t| !t.is_empty())
                .unwrap_or(meno)
        };
        s.nazvy.push(nazov);
    }
    Some(s)
}

/// **Zmaže** `cesty` v koreni druhu (`<zaklad>/ORCHIDEA/<DRUH>`): najprv všetky presunie do `ORCHIDEA/.kos/`
/// (z indexu rodiča vyškrtne), potom kôš vyprázdni. Zlá cesta = nič sa nezmaže (`None`). Vráti súhrn.
pub fn zmaz(zaklad: &Path, druh: Druh, cesty: &[String]) -> Option<SuhrnMazania> {
    let koren = zaklad.join(druh.koren());
    let s = suhrn_mazania(&koren, cesty)?;
    let cesty: Vec<PathBuf> = cesty.iter().map(|c| cesta_v_koreni(&koren, c)).collect::<Option<_>>()?;
    let kos = zaklad.join(ORCHIDEA).join(KOS);
    std::fs::create_dir_all(&kos).ok()?;
    for (i, p) in cesty.iter().enumerate() {
        // už presunuté s rodičom z toho istého zoznamu
        if std::fs::symlink_metadata(p).is_err() {
            continue;
        }
        let meno = p.file_name()?.to_string_lossy().into_owned();
        std::fs::rename(p, kos.join(format!("{i}.{}", cas_ns()))).ok()?;
        if let Some(rodic) = p.parent() {
            let mut index = citaj_index(rodic);
            let n = index.len();
            index.retain(|x| x.meno != meno);
            if index.len() != n {
                let _ = zapis_index(rodic, &index);
            }
        }
    }
    let _ = priprav(zaklad);
    Some(s)
}

/// **Fotorámik:** skryté albumy (bezpečné mená v `ORCHIDEA/FOTKY`).
pub fn skryte_vo_fotoramiku(koren_fotiek: &Path) -> Vec<String> {
    std::fs::read_to_string(koren_fotiek.join(SUBOR_SKRYTYCH))
        .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

/// **Fotorámik:** uloží skryté albumy (len existujúce priečinky koreňa). Vráti ich počet.
pub fn nastav_skryte(koren_fotiek: &Path, skryte: &[String]) -> io::Result<usize> {
    let platne: Vec<&String> = skryte
        .iter()
        .filter(|m| !m.starts_with('.') && !m.contains(['/', '\\']) && je_priecinok(&koren_fotiek.join(m)))
        .collect();
    if platne.is_empty() {
        return match std::fs::remove_file(koren_fotiek.join(SUBOR_SKRYTYCH)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(0),
        };
    }
    let t: String = platne.iter().map(|m| format!("{m}\n")).collect();
    zapis_atomovo(&koren_fotiek.join(SUBOR_SKRYTYCH), t.as_bytes())?;
    Ok(platne.len())
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
    use orchidea_tv::texty::Jazyk;

    pub(crate) fn priecinok_skusky(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("h429-{meno}-{}-{}", std::process::id(), cas_ns()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn jpeg(odtien: u8) -> Vec<u8> {
        let o = Obraz::novy(16, 8, Model::Rgb, false, Vzorky::U8(vec![odtien; 16 * 8 * 3])).unwrap();
        orchidea_formaty::zapis(&o, orchidea_formaty::Format::Jpeg).unwrap()
    }

    /// FLAC: STREAMINFO a VORBIS_COMMENT (titul, interpret).
    pub(crate) fn flac(titul: &str) -> Vec<u8> {
        let mut d = b"fLaC".to_vec();
        d.extend([0x00, 0, 0, 34]);
        d.extend([0u8; 34]);
        let mut vc = Vec::new();
        vc.extend(4u32.to_le_bytes());
        vc.extend(b"orch");
        let polozky = [format!("TITLE={titul}"), "ARTIST=Kapela".to_string()];
        vc.extend((polozky.len() as u32).to_le_bytes());
        for p in &polozky {
            vc.extend((p.len() as u32).to_le_bytes());
            vc.extend(p.as_bytes());
        }
        d.push(0x84);
        d.extend(&(vc.len() as u32).to_be_bytes()[1..]);
        d.extend(vc);
        d.extend(vec![0u8; 2000]);
        d
    }

    /// Začiatok súboru Matroska (EBML, DocType „matroska“).
    pub(crate) fn mkv() -> Vec<u8> {
        let mut d = vec![0x1A, 0x45, 0xDF, 0xA3, 0x93, 0x42, 0x82, 0x88];
        d.extend(b"matroska");
        d.extend(vec![0u8; 3000]);
        d
    }

    fn ciel<'a>(album: &'a str, rel: &'a [String]) -> Ciel<'a> {
        Ciel { album, rel, jazyk: Jazyk::Sk, volne: None, fotiek: 0 }
    }

    #[test]
    fn h429_bezpecne_mena() {
        assert_eq!(bezpecne_meno("Moje najlepšie"), "moje_najlepsie");
        assert_eq!(bezpecne_meno("Žluťoučký kůň úpěl ďábelské ódy"), "zlutoucky_kun_upel_dabelske_ody");
        assert_eq!(bezpecne_meno("  ../..  "), "bez_mena");
        assert_eq!(bezpecne_meno("音楽"), "bez_mena");
        assert_eq!(bezpecne_meno(".skryte"), "skryte");
        assert_eq!(bezpecne_meno("CON"), "con_");
        assert_eq!(bezpecne_meno("AC/DC – Back in Black (1980)"), "ac_dc_back_in_black_1980");
        assert!(bezpecne_meno(&"á".repeat(300)).len() <= NAJVIAC_DLZKA_MENA);
        assert_eq!(meno_suboru("C:\\fotky\\IMG 001.JPG"), Some(("img_001".into(), "IMG 001.JPG".into())));
        assert_eq!(meno_suboru("../../etc/passwd").map(|x| x.0), Some("passwd".into()));
        assert_eq!(meno_suboru(".."), None);
        assert_eq!(segmenty("Interpret/Album").unwrap(), vec!["Interpret", "Album"]);
        for zla in ["/etc", "a/../b", "a//b", "a\\b", "C:x", "a/./b", "1/2/3/4/5/6/7", " /a"] {
            assert_eq!(segmenty(zla), None, "{zla}");
        }
        assert_eq!(segmenty("1/2/3/4/5/6").map(|v| v.len()), Some(6));
    }

    #[test]
    fn h429_priecinky_s_peknym_nazvom_a_zhodou() {
        let k = priecinok_skusky("nazvy");
        let a = priecinok(&k, "Moje najlepšie").unwrap();
        assert_eq!(a, k.join("moje_najlepsie"));
        assert_eq!(nazov_priecinka(&a), "Moje najlepšie");
        assert_eq!(priecinok(&k, "Moje najlepšie").unwrap(), a, "ten istý názov = ten istý priečinok");
        let b = priecinok(&k, "Moje najlepsie!").unwrap();
        assert_eq!(b, k.join("moje_najlepsie_2"), "iný názov, rovnaké bezpečné meno → _2");
        std::fs::create_dir(k.join("sukromne")).unwrap();
        assert_eq!(priecinok(&k, "sukromne").unwrap(), k.join("sukromne"), "priečinok bez .nazov podľa mena");
        assert_eq!(najdi(&k, "Moje najlepšie", &[]), Some(a));
        assert_eq!(najdi(&k, "Neexistuje", &[]), None);
        let _ = std::fs::remove_dir_all(&k);
    }

    #[test]
    fn h429_druh_podla_obsahu() {
        assert_eq!(druh_podla_obsahu(&jpeg(1), "x.png"), Ok((Druh::Fotky, "jpg")), "prípona klame");
        assert_eq!(druh_podla_obsahu(&flac("a"), "x.jpg"), Ok((Druh::Hudba, "flac")));
        assert_eq!(druh_podla_obsahu(&mkv(), "x"), Ok((Druh::Videa, "mkv")));
        let heic = [&[0, 0, 0, 24][..], b"ftypheic", &[0u8; 64]].concat();
        assert_eq!(druh_podla_obsahu(&heic, "a.heic"), Err(Zamietnutie::Heic));
        let m4a = [&[0, 0, 0, 24][..], b"ftypM4A ", &[0u8; 64]].concat();
        assert_eq!(druh_podla_obsahu(&m4a, "a"), Ok((Druh::Hudba, "m4a")));
        let mp4 = [&[0, 0, 0, 24][..], b"ftypisom", &[0u8; 64], b"hdlr\0\0\0\0\0\0\0\0vide"].concat();
        assert_eq!(druh_podla_obsahu(&mp4, "a.m4a"), Ok((Druh::Videa, "mp4")));
        let mp4_bez_moov = [&[0, 0, 0, 24][..], b"ftypisom", &[0u8; 64]].concat();
        assert_eq!(druh_podla_obsahu(&mp4_bez_moov, "pieseň.m4a").map(|x| x.0), Ok(Druh::Hudba));
        assert_eq!(druh_podla_obsahu(&mp4_bez_moov, "video.mp4").map(|x| x.0), Ok(Druh::Videa));
        let vorbis = [b"OggS\0\x02".as_slice(), &[0u8; 22], b"\x01vorbis", &[0u8; 64]].concat();
        assert_eq!(druh_podla_obsahu(&vorbis, "a.ogg"), Err(Zamietnutie::Vorbis));
        let opus = [b"OggS\0\x02".as_slice(), &[0u8; 22], b"OpusHead", &[0u8; 64]].concat();
        assert_eq!(druh_podla_obsahu(&opus, "a"), Ok((Druh::Hudba, "opus")));
        assert_eq!(druh_podla_obsahu(b"RIFF\0\0\0\0WAVEfmt ", "a.wav"), Err(Zamietnutie::Typ));
        assert_eq!(druh_podla_obsahu(b"%PDF-1.7", "a.jpg"), Err(Zamietnutie::Typ));
        assert_eq!(titul_skladby(&flac("Pieseň"), None), "Kapela – Pieseň");
    }

    #[test]
    fn h429_prijatie_podla_druhu_atomovo_a_odmietnutia() {
        let z = priecinok_skusky("prijem");
        priprav(&z).unwrap();
        let rel = vec!["Výlet 2026".to_string()];
        let j = jpeg(40);
        let c = ciel("", &rel);
        assert_eq!(
            prijmi(&z, &c, "IMG 1.jpg", &mut &j[..], j.len() as u64),
            Ok(Prijatie::Novy(Druh::Fotky, j.len() as u64))
        );
        let dir = z.join("ORCHIDEA/FOTKY/z_telefonu/vylet_2026");
        assert_eq!(std::fs::read(dir.join("img_1.jpg")).unwrap(), j);
        assert_eq!(nazov_priecinka(&z.join("ORCHIDEA/FOTKY/z_telefonu")), "Z telefónu");
        assert!(uz_je(&dir, "IMG 1.jpg", j.len() as u64));
        assert!(!uz_je(&dir, "IMG 1.jpg", 1));
        assert_eq!(
            prijmi(&z, &c, "kópia.jpg", &mut &j[..], j.len() as u64),
            Ok(Prijatie::Rovnaky(Druh::Fotky))
        );
        let j2 = jpeg(90);
        prijmi(&z, &c, "IMG 1.jpg", &mut &j2[..], j2.len() as u64).unwrap();
        assert!(dir.join("img_1_2.jpg").is_file());
        // skladba a video v tom istom prenose → HUDBA a VIDEA s tým istým albumom
        let c2 = ciel("Moje najlepšie", &rel);
        let f = flac("Pieseň");
        assert_eq!(
            prijmi(&z, &c2, "01 Pieseň.flac", &mut &f[..], f.len() as u64).map(|p| p.druh()),
            Ok(Druh::Hudba)
        );
        let hd = z.join("ORCHIDEA/HUDBA/moje_najlepsie/vylet_2026");
        assert!(hd.join("01_piesen.flac").is_file());
        assert_eq!(citaj_index(&hd)[0].titul, "Kapela – Pieseň");
        let v = mkv();
        assert_eq!(
            prijmi(&z, &c2, "film.mkv", &mut &v[..], v.len() as u64).map(|p| p.druh()),
            Ok(Druh::Videa)
        );
        assert!(z.join("ORCHIDEA/VIDEA/moje_najlepsie/vylet_2026/film.mkv").is_file());
        // odmietnutia – nič v albume ani v .prijem
        let falosny = b"\x89PNX nie je obrazok".to_vec();
        let heic = [&[0, 0, 0, 24][..], b"ftypheic", &[0u8; 64]].concat();
        let plna = Ciel { volne: Some(100 << 20), ..c.clone() };
        let plny_album = Ciel { fotiek: crate::setric_album::NAJVIAC_FOTIEK, ..c.clone() };
        let pripady: Vec<(&Ciel, Vec<u8>, u64, Zamietnutie)> = vec![
            (&c, falosny.clone(), falosny.len() as u64, Zamietnutie::Typ),
            (&c, heic.clone(), heic.len() as u64, Zamietnutie::Heic),
            (&c, j.clone(), NAJVIAC_VIDEO + 1, Zamietnutie::Velka),
            (&plna, j.clone(), j.len() as u64, Zamietnutie::Miesto),
            (&plny_album, j.clone(), j.len() as u64, Zamietnutie::PlnyAlbum),
            (&c, j[..100].to_vec(), j.len() as u64, Zamietnutie::Prerusene),
        ];
        for (c, d, n, cakane) in pripady {
            assert_eq!(prijmi(&z, c, "x.jpg", &mut &d[..], n), Err(cakane));
        }
        // fotka nad 32 MB (veľkosť z hlavičky žiadosti) – odmietnutá po rozpoznaní, ďalej sa nečíta
        let mut velka = j.clone();
        velka.resize(NA_ROZPOZNANIE + 10, 0);
        assert_eq!(prijmi(&z, &c, "v.jpg", &mut &velka[..], NAJVIAC_FOTKA + 1), Err(Zamietnutie::Velka));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4, "2 fotky, .nazov, .nazvy");
        assert_eq!(std::fs::read_dir(z.join("ORCHIDEA/.prijem")).unwrap().count(), 0, "dočasné súbory preč");
        // výpadok prúdu: zvyšok v .prijem sa pri ďalšom otvorení vyčistí
        std::fs::write(z.join("ORCHIDEA/.prijem/1.2"), b"polovica").unwrap();
        assert_eq!(priprav(&z).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&z);
    }

    #[test]
    fn h429_strom_suhrn_a_mazanie_cez_kos() {
        let z = priecinok_skusky("mazanie");
        priprav(&z).unwrap();
        let rel = vec!["Kapela".to_string()];
        let c = ciel("Moje najlepšie", &rel);
        let (f, f2) = (flac("A"), flac("B"));
        prijmi(&z, &c, "a.flac", &mut &f[..], f.len() as u64).unwrap();
        prijmi(&z, &c, "b.flac", &mut &f2[..], f2.len() as u64).unwrap();
        let k = z.join(Druh::Hudba.koren());
        let s = strom(&k);
        assert_eq!(s[0].nazov, "Moje najlepšie");
        assert_eq!((s[0].suborov, s[0].bajtov), (2, (f.len() + f2.len()) as u64));
        assert!(s.iter().any(|u| !u.priecinok && u.nazov == "Kapela – B"));
        // mimo koreňa, .., skryté, odkaz von, koreň sám – nič
        let mimo = priecinok_skusky("mimo");
        std::fs::write(mimo.join("dolezite.txt"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&mimo, k.join("odkaz")).unwrap();
        for zla in
            ["", "..", "../FOTKY", "moje_najlepsie/../..", ".nazvy", "/etc", "odkaz", "odkaz/dolezite.txt"]
        {
            assert_eq!(suhrn_mazania(&k, &[zla.into()]), None, "{zla}");
            assert_eq!(zmaz(&z, Druh::Hudba, &[zla.into()]), None, "{zla}");
        }
        assert!(mimo.join("dolezite.txt").is_file());
        assert!(z.join("ORCHIDEA/FOTKY").is_dir());
        // súhrn nič nemaže (potvrdenie), potom súbor a celý priečinok
        let sm = suhrn_mazania(&k, &["moje_najlepsie".into()]).unwrap();
        assert_eq!((sm.priecinkov, sm.suborov), (2, 2));
        assert_eq!(sm.nazvy, vec!["Moje najlepšie"]);
        let dir = k.join("moje_najlepsie/kapela");
        assert!(dir.join("a.flac").is_file(), "súhrn nič nemaže");
        assert_eq!(zmaz(&z, Druh::Hudba, &["moje_najlepsie/kapela/a.flac".into()]).unwrap().suborov, 1);
        assert!(!dir.join("a.flac").exists());
        assert_eq!(citaj_index(&dir).len(), 1, "index bez zmazaného");
        zmaz(&z, Druh::Hudba, &["moje_najlepsie".into()]).unwrap();
        assert!(!k.join("moje_najlepsie").exists());
        assert_eq!(std::fs::read_dir(z.join("ORCHIDEA/.kos")).unwrap().count(), 0, "kôš vyprázdnený");
        // prerušené mazanie (výpadok po presune do koša) – kôš sa vyprázdni pri ďalšom otvorení
        std::fs::create_dir_all(z.join("ORCHIDEA/.kos/0.1/x")).unwrap();
        assert_eq!(priprav(&z).unwrap(), 1);
        let _ = std::fs::remove_dir_all(&z);
        let _ = std::fs::remove_dir_all(&mimo);
    }

    #[test]
    fn h429_fotoramik_skryte_albumy() {
        let k = priecinok_skusky("skryte");
        priecinok(&k, "Výlet").unwrap();
        assert_eq!(nastav_skryte(&k, &["vylet".into(), "neexistuje".into(), "../x".into()]).unwrap(), 1);
        assert_eq!(skryte_vo_fotoramiku(&k), vec!["vylet"]);
        nastav_skryte(&k, &[]).unwrap();
        assert!(skryte_vo_fotoramiku(&k).is_empty());
        let _ = std::fs::remove_dir_all(&k);
    }
}
