//! **H424 – LÝRA – Moje médiá: zariadenia a prehľad súborov.**
//!
//! - **Zariadenia** ([`zariadenia_v`]): USB kľúče a disky (`sd*`) a pamäťové karty (`mmcblk*` typu SD) z `sysfs` –
//!   bez čítania zo zariadenia. **Nosič systému** (karta alebo USB kľúč, z ktorého krabička beží) a **vnútorná
//!   pamäť eMMC** sa nikdy neponúknu ani nepripoja (do vnútornej pamäte krabičky sa nesiaha).
//! - **Prehľad** ([`prehladaj`]): jeden prechod priečinkov zariadenia (len mená, veľkosti a časy – súbory sa
//!   neotvárajú), ohraničený počtom súborov, priečinkov a hĺbkou. Skryté súbory a systémové priečinky sa vynechajú.
//!   Priečinok so súborom [`SUBOR_NAZVU`] (`.nazov`, UTF-8) má **pekný názov** z neho – nahrávanie z telefónu a
//!   počítača (H429) ukladá do priečinkov s bezpečným menom (ASCII) a názov s diakritikou dáva sem. Rovnako
//!   **pekné mená súborov** zo súboru [`SUBOR_NAZVOV`] (`.nazvy`): titul skladby zo značiek, inak pôvodné meno.
//! - **Zoznamy** ([`Index::zoznam`]): záložky Hudba, Videá a Fotky ukazujú **albumy** – priečinky, ktoré priamo
//!   obsahujú súbory daného druhu (strom je sploštený: album → súbory, najviac jedna úroveň); jediný album sa
//!   ukáže rovno ako zoznam súborov. Záložka Priečinky ukazuje zariadenie tak, ako je uložené. Zoradenie podľa
//!   názvu (abeceda češtiny a slovenčiny, čísla podľa hodnoty) alebo od najnovšieho.
//! - **Médiá v krabičke** ([`KNIZNICA_KRABICKY`]): priečinky na dátovom oddiele nosiča systému – rodinný album
//!   šetriča a priečinky nahrávania z telefónu a počítača. **Jedno miesto na zmenu**, keď H429 umiestnenie potvrdí.
//!
//! Súkromie: mená súborov a priečinkov nejdú do denníka – len počty.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use orchidea_tv::lyra::{DruhMiesta, DruhPolozky, Polozka, Zalozka, Zoradenie};
use orchidea_tv::texty::Jazyk;

/// Najviac súborov médií v prehľade jedného zariadenia (ďalšie sa vynechajú – v denníku „nad limit“).
pub const NAJVIAC_SUBOROV: usize = 20_000;
/// Najviac priečinkov v prehľade.
pub const NAJVIAC_PRIECINKOV: usize = 4_000;
/// Najväčšia hĺbka priečinkov.
pub const NAJVIAC_HLBKA: usize = 8;
/// Súbor s pekným názvom priečinka (`.nazov`, UTF-8, prvý riadok) a súbor s peknými menami súborov priečinka
/// (`.nazvy`: riadky `meno_na_disku⇥veľkosť⇥odtlačok⇥pôvodné_meno⇥titul`) – mená z nahrávania H429
/// (`albumy`), aby LÝRA a nahrávanie nemali dve kópie.
pub use crate::albumy::{SUBOR_NAZVOV, SUBOR_NAZVU};
/// Najdlhší pekný názov (znakov).
const NAJVIAC_NAZOV: usize = 80;
/// Najdlhšie pekné meno súboru (znakov) – titul skladby „Interpret – Názov“ býva dlhší ako meno priečinka.
const NAJVIAC_MENO_SUBORU: usize = 160;
/// Najväčší súbor [`SUBOR_NAZVOV`], ktorý sa číta (20 000 súborov po sto bajtoch).
const NAJVIAC_SUBOR_NAZVOV: u64 = 2 << 20;
/// Identifikátor položky obrazovky: priečinok má tento bit, súbor nie.
pub const BIT_PRIECINKA: u32 = 1 << 31;
/// Najmenší oddiel, ktorý sa ponúkne (menšie sú zavádzacie a servisné oddiely).
const NAJMENSI_ODDIEL_SEKTOROV: u64 = (32 << 20) / 512;

/// Druh média podľa prípony súboru.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Druh {
    Video,
    Fotka,
    Hudba,
}

impl Druh {
    pub const VSETKY: [Druh; 3] = [Druh::Video, Druh::Fotka, Druh::Hudba];

    fn index(self) -> usize {
        match self {
            Druh::Video => 0,
            Druh::Fotka => 1,
            Druh::Hudba => 2,
        }
    }

    pub fn polozky(self) -> DruhPolozky {
        match self {
            Druh::Video => DruhPolozky::Video,
            Druh::Fotka => DruhPolozky::Fotka,
            Druh::Hudba => DruhPolozky::Hudba,
        }
    }

    /// Druh záložky (`None` = Priečinky – všetky druhy; Rádiá a Hry nie sú súbory).
    pub fn zalozky(z: Zalozka) -> Option<Druh> {
        match z {
            Zalozka::Hudba => Some(Druh::Hudba),
            Zalozka::Videa => Some(Druh::Video),
            Zalozka::Fotky => Some(Druh::Fotka),
            Zalozka::Radia | Zalozka::Hry | Zalozka::Priecinky => None,
        }
    }
}

/// Prípony videí: kontajnery, ktoré prehrávač otvorí, a bežné ďalšie (tie sa v zozname ukážu a pri otvorení
/// dostane človek hlásenie, prečo nejdú – súbor nesmie „zmiznúť“).
const VIDEA: [&str; 20] = [
    "mkv", "webm", "mp4", "m4v", "mov", "ts", "m2ts", "mts", "3gp", "avi", "mpg", "mpeg", "wmv", "flv",
    "vob", "divx", "asf", "ogv", "rm", "rmvb",
];
/// Prípony fotiek (HEIC, GIF a BMP krabička zatiaľ nezobrazí – pri otvorení hlásenie).
const FOTKY: [&str; 13] =
    ["jpg", "jpeg", "jpe", "jfif", "png", "webp", "tif", "tiff", "jxl", "heic", "heif", "gif", "bmp"];
/// Prípony hudby (WAV, WMA a APE krabička zatiaľ neprehrá – pri otvorení hlásenie).
const HUDBA: [&str; 17] = [
    "mp3", "mp2", "flac", "m4a", "m4b", "aac", "ogg", "oga", "opus", "ac3", "eac3", "ec3", "mka", "wav",
    "wma", "ape", "aiff",
];

/// Druh súboru podľa mena (prípona bez ohľadu na veľkosť písmen); skrytý súbor (bodka na začiatku, aj `._` z
/// macOS) a súbor bez známej prípony = `None`.
pub fn druh_suboru(meno: &str) -> Option<Druh> {
    if meno.starts_with('.') {
        return None;
    }
    let (zaklad, pripona) = meno.rsplit_once('.')?;
    if zaklad.is_empty() {
        return None;
    }
    let p = pripona.to_ascii_lowercase();
    let p = p.as_str();
    if VIDEA.contains(&p) {
        Some(Druh::Video)
    } else if FOTKY.contains(&p) {
        Some(Druh::Fotka)
    } else if HUDBA.contains(&p) {
        Some(Druh::Hudba)
    } else {
        None
    }
}

/// Meno súboru na obrazovke: bez prípony (meno bez bodky celé).
pub fn nazov_suboru(meno: &str) -> String {
    match meno.rsplit_once('.') {
        Some((z, _)) if !z.is_empty() => z.to_string(),
        _ => meno.to_string(),
    }
}

/// Priečinky, ktoré sa neprehľadávajú (systémové a odpadkové koše), a skryté (bodka na začiatku).
fn vynechany_priecinok(meno: &str) -> bool {
    meno.starts_with('.')
        || ["System Volume Information", "$RECYCLE.BIN", "RECYCLER", "LOST.DIR", "lost+found", "FOUND.000"]
            .iter()
            .any(|m| meno.eq_ignore_ascii_case(m))
}

/// Pekný názov z obsahu súboru [`SUBOR_NAZVU`]: prvý neprázdny riadok bez riadiacich znakov, najviac
/// [`NAJVIAC_NAZOV`] znakov; prázdny alebo nečitateľný (nie UTF-8) = `None`.
pub fn pekny_nazov(obsah: &[u8]) -> Option<String> {
    let t = std::str::from_utf8(obsah).ok()?;
    let t = t.trim_start_matches('\u{feff}');
    let riadok = t.lines().map(str::trim).find(|r| !r.is_empty())?;
    let n: String = riadok.chars().filter(|c| !c.is_control()).take(NAJVIAC_NAZOV).collect();
    let n = n.trim().to_string();
    (!n.is_empty()).then_some(n)
}

/// Pekné mená súborov z obsahu [`SUBOR_NAZVOV`]: meno na disku → meno na obrazovke. Titul skladby (piate pole),
/// inak pôvodné meno bez prípony (štvrté pole); riadok bez nich, s prázdnym menom alebo s nečitateľnou veľkosťou
/// sa preskočí (súbor sa ukáže menom na disku) – rovnaké pravidlá ako pri zápise (H429).
pub fn pekne_mena(obsah: &str) -> std::collections::BTreeMap<String, String> {
    let cisty = |t: &str| -> String {
        let t: String = t.chars().filter(|c| !c.is_control()).take(NAJVIAC_MENO_SUBORU).collect();
        t.trim().to_string()
    };
    obsah
        .lines()
        .filter_map(|r| {
            let mut c = r.split('\t');
            let meno = c.next().filter(|m| !m.is_empty())?;
            c.next()?.trim().parse::<u64>().ok()?;
            let _odtlacok = c.next()?;
            let povodne = c.next().unwrap_or("");
            let titul = cisty(c.next().unwrap_or(""));
            let nazov = if titul.is_empty() { cisty(&nazov_suboru(povodne.trim())) } else { titul };
            (!nazov.is_empty()).then(|| (meno.to_string(), nazov))
        })
        .collect()
}

/// Pekné mená súborov priečinka `priecinok` (prázdne, keď súbor [`SUBOR_NAZVOV`] nemá alebo je priveľký).
fn citaj_pekne_mena(priecinok: &Path) -> std::collections::BTreeMap<String, String> {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(priecinok.join(SUBOR_NAZVOV)) else { return Default::default() };
    if f.metadata().map_or(true, |m| m.len() > NAJVIAC_SUBOR_NAZVOV) {
        return Default::default();
    }
    let mut t = String::new();
    match f.take(NAJVIAC_SUBOR_NAZVOV).read_to_string(&mut t) {
        Ok(_) => pekne_mena(&t),
        Err(_) => Default::default(),
    }
}

/// Súbor média v prehľade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subor {
    /// cesta vzhľadom na koreň zariadenia
    pub cesta: PathBuf,
    /// meno na obrazovke (bez prípony)
    pub nazov: String,
    pub druh: Druh,
    pub velkost: u64,
    /// čas zmeny (s od 1. 1. 1970; 0 = neznámy)
    pub zmeneny: i64,
    /// priečinok, v ktorom je (poradie v [`Index::priecinky`])
    pub priecinok: u32,
}

/// Priečinok v prehľade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priecinok {
    /// cesta vzhľadom na koreň zariadenia (koreň = prázdna)
    pub cesta: PathBuf,
    /// meno na obrazovke (pekný názov, ak ho priečinok má)
    pub nazov: String,
    pub rodic: Option<u32>,
    pub deti: Vec<u32>,
    pub subory: Vec<u32>,
    /// médiá v priečinku aj s podpriečinkami podľa druhu ([`Druh::index`])
    pub pocty: [u32; 3],
}

/// Prehľad médií jedného zariadenia. Priečinok 0 je koreň.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Index {
    pub priecinky: Vec<Priecinok>,
    pub subory: Vec<Subor>,
    /// zariadenie má viac súborov alebo priečinkov, ako sa do prehľadu zmestí
    pub nad_limit: bool,
    /// priečinky, ktoré sa nedali čítať
    pub chyby: usize,
}

/// Časť zariadenia na prehľadanie: priečinok vzhľadom na koreň, druh (`None` = všetky) a meno albumu, pod ktorým
/// sa jeho priame súbory ukážu (`None` = patria rovno koreňu prehľadu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastPrehladu {
    pub cesta: PathBuf,
    pub druh: Option<Druh>,
    pub album: Option<String>,
}

impl CastPrehladu {
    /// Celé zariadenie (USB kľúč, karta).
    pub fn cele() -> Vec<CastPrehladu> {
        vec![CastPrehladu { cesta: PathBuf::new(), druh: None, album: None }]
    }
}

/// Priečinok médií v krabičke (dátový oddiel nosiča systému).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KorenKniznice {
    /// cesta na dátovom oddiele
    pub cesta: &'static str,
    pub druh: Druh,
    /// priame súbory priečinka sú album s týmto menom (česky, slovensky, anglicky); `None` = albumy sú až jeho
    /// podpriečinky
    pub album: Option<[&'static str; 3]>,
}

/// **Médiá v krabičke** – kde ich LÝRA hľadá. Rodinný album je priečinok šetriča
/// ([`crate::setric_album::PRIECINOK_ALBUMU`]); `ORCHIDEA/FOTKY/<priečinok>/` a `ORCHIDEA/HUDBA/<priečinok>/` plní
/// nahrávanie z telefónu a počítača (H429 – priečinky s bezpečným menom a pekným názvom v [`SUBOR_NAZVU`]).
/// Zmena umiestnenia = zmena tejto tabuľky.
pub const KNIZNICA_KRABICKY: [KorenKniznice; 3] = [
    KorenKniznice {
        cesta: crate::setric_album::PRIECINOK_ALBUMU,
        druh: Druh::Fotka,
        album: Some(["Rodinné album", "Rodinný album", "Family album"]),
    },
    KorenKniznice { cesta: "ORCHIDEA/FOTKY", druh: Druh::Fotka, album: None },
    KorenKniznice { cesta: "ORCHIDEA/HUDBA", druh: Druh::Hudba, album: None },
];

/// Časti prehľadu médií v krabičke v jazyku `j`.
pub fn casti_kniznice(j: Jazyk) -> Vec<CastPrehladu> {
    let i = match j {
        Jazyk::Cs => 0,
        Jazyk::Sk => 1,
        Jazyk::En => 2,
    };
    KNIZNICA_KRABICKY
        .iter()
        .map(|k| CastPrehladu {
            cesta: PathBuf::from(k.cesta),
            druh: Some(k.druh),
            album: k.album.map(|m| m[i].to_string()),
        })
        .collect()
}

/// Prehľadá `casti` zariadenia pripojeného v `koren`. `prerusit` = LÝRA sa zavrela (prehľad sa zahodí).
pub fn prehladaj(koren: &Path, casti: &[CastPrehladu], prerusit: &AtomicBool) -> Index {
    let mut ix = Index::default();
    ix.priecinky.push(Priecinok {
        cesta: PathBuf::new(),
        nazov: String::new(),
        rodic: None,
        deti: Vec::new(),
        subory: Vec::new(),
        pocty: [0; 3],
    });
    for c in casti {
        if prerusit.load(Ordering::Relaxed) {
            break;
        }
        let ciel = match &c.album {
            // priame súbory časti sú album: vlastný priečinok pod koreňom prehľadu
            Some(meno) if !c.cesta.as_os_str().is_empty() => {
                if !koren.join(&c.cesta).is_dir() {
                    continue;
                }
                let i = ix.priecinky.len() as u32;
                ix.priecinky.push(Priecinok {
                    cesta: c.cesta.clone(),
                    nazov: meno.clone(),
                    rodic: Some(0),
                    deti: Vec::new(),
                    subory: Vec::new(),
                    pocty: [0; 3],
                });
                ix.priecinky[0].deti.push(i);
                i
            }
            _ => 0,
        };
        prehladaj_priecinok(&mut ix, koren, &c.cesta, ciel, c.druh, 0, prerusit);
    }
    // počty s podpriečinkami: deti majú vždy vyššie poradie ako rodič – stačí prejsť od konca
    for i in (0..ix.priecinky.len()).rev() {
        let mut p = [0u32; 3];
        for &s in &ix.priecinky[i].subory {
            p[ix.subory[s as usize].druh.index()] += 1;
        }
        for &d in &ix.priecinky[i].deti {
            for (a, b) in p.iter_mut().zip(ix.priecinky[d as usize].pocty) {
                *a += b;
            }
        }
        ix.priecinky[i].pocty = p;
    }
    ix
}

/// Jeden priečinok `rel` (vzhľadom na `koren`) do priečinka prehľadu `ciel`; podpriečinky rekurzívne.
fn prehladaj_priecinok(
    ix: &mut Index,
    koren: &Path,
    rel: &Path,
    ciel: u32,
    druh: Option<Druh>,
    hlbka: usize,
    prerusit: &AtomicBool,
) {
    let Ok(rd) = std::fs::read_dir(koren.join(rel)) else {
        // časť, ktorá na zariadení nie je (prázdna knižnica), nie je chyba čítania
        if hlbka > 0 {
            ix.chyby += 1;
        }
        return;
    };
    // pekné mená súborov (H429) – jedno otvorenie malého súboru, len keď v priečinku je
    let mena = citaj_pekne_mena(&koren.join(rel));
    let mut podpriecinky: Vec<std::ffi::OsString> = Vec::new();
    for e in rd.flatten() {
        if prerusit.load(Ordering::Relaxed) {
            return;
        }
        let Ok(t) = e.file_type() else { continue };
        let meno_os = e.file_name();
        let Some(meno) = meno_os.to_str() else { continue };
        // mená s riadiacimi znakmi (poškodený súborový systém) sa vynechajú – neprešli by riadkom úlohy prehrávača
        if meno.chars().any(char::is_control) {
            continue;
        }
        if t.is_dir() {
            if hlbka < NAJVIAC_HLBKA && !vynechany_priecinok(meno) {
                podpriecinky.push(meno_os);
            }
        } else if t.is_file()
            && let Some(d) = druh_suboru(meno).filter(|d| druh.is_none_or(|x| x == *d))
        {
            if ix.subory.len() >= NAJVIAC_SUBOROV {
                ix.nad_limit = true;
                continue;
            }
            let m = e.metadata().ok();
            let zmeneny = m
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let i = ix.subory.len() as u32;
            ix.subory.push(Subor {
                cesta: rel.join(meno),
                nazov: mena.get(meno).cloned().unwrap_or_else(|| nazov_suboru(meno)),
                druh: d,
                velkost: m.map_or(0, |m| m.len()),
                zmeneny,
                priecinok: ciel,
            });
            ix.priecinky[ciel as usize].subory.push(i);
        }
    }
    // poradie priečinkov nezávisí od poradia položiek súborového systému
    podpriecinky.sort();
    for meno in podpriecinky {
        if ix.priecinky.len() >= NAJVIAC_PRIECINKOV {
            ix.nad_limit = true;
            return;
        }
        let cesta = rel.join(&meno);
        // pekný názov len keď súbor s názvom je (jedno otvorenie malého súboru; inak žiadne čítanie navyše)
        let pekny = std::fs::File::open(koren.join(&cesta).join(SUBOR_NAZVU)).ok().and_then(|f| {
            use std::io::Read;
            let mut b = Vec::new();
            f.take(1024).read_to_end(&mut b).ok()?;
            pekny_nazov(&b)
        });
        let i = ix.priecinky.len() as u32;
        ix.priecinky.push(Priecinok {
            cesta: cesta.clone(),
            nazov: pekny.unwrap_or_else(|| meno.to_string_lossy().into_owned()),
            rodic: Some(ciel),
            deti: Vec::new(),
            subory: Vec::new(),
            pocty: [0; 3],
        });
        ix.priecinky[ciel as usize].deti.push(i);
        prehladaj_priecinok(ix, koren, &cesta, i, druh, hlbka + 1, prerusit);
    }
}

/// Kľúč zoradenia mena: časti z písmen podľa abecedy češtiny a slovenčiny ([`super::super::kluc_abecedy`]) a čísla
/// podľa hodnoty („IMG_2“ pred „IMG_10“).
pub fn kluc_mena(meno: &str) -> Vec<(u8, u64, Vec<u16>)> {
    let mut v = Vec::new();
    let mut text = String::new();
    let mut cislo: Option<u64> = None;
    for c in meno.chars() {
        match c.to_digit(10) {
            Some(d) => {
                if !text.is_empty() {
                    v.push((1, 0, super::super::kluc_abecedy(&std::mem::take(&mut text))));
                }
                cislo = Some(cislo.unwrap_or(0).saturating_mul(10).saturating_add(u64::from(d)));
            }
            None => {
                if let Some(n) = cislo.take() {
                    v.push((0, n, Vec::new()));
                }
                text.push(c);
            }
        }
    }
    if let Some(n) = cislo {
        v.push((0, n, Vec::new()));
    }
    if !text.is_empty() {
        v.push((1, 0, super::super::kluc_abecedy(&text)));
    }
    v
}

/// Dátum (rok, mesiac, deň) miestneho času z času Unix; 0 a záporný = neznámy.
fn datum(unix_s: i64) -> Option<(u16, u8, u8)> {
    (unix_s > 0).then(|| {
        let (d, _) = super::super::miestny_cas(unix_s);
        (d.rok, d.mesiac, d.den)
    })
}

/// Čo je na začiatku záložky druhu `d`: albumy, alebo rovno súbory jediného albumu.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Zaciatok {
    /// albumy (priečinky s priamymi súbormi druhu, bez koreňa) a súbory druhu priamo v koreni
    Albumy(Vec<u32>, Vec<u32>),
    /// jediný album – jeho súbory rovno
    Subory(Vec<u32>),
}

impl Index {
    pub fn subor(&self, id: u32) -> Option<&Subor> {
        (id & BIT_PRIECINKA == 0).then(|| self.subory.get(id as usize)).flatten()
    }

    pub fn priecinok(&self, id: u32) -> Option<&Priecinok> {
        (id & BIT_PRIECINKA != 0).then(|| self.priecinky.get((id & !BIT_PRIECINKA) as usize)).flatten()
    }

    /// Počet súborov druhu `d` na zariadení.
    pub fn pocet(&self, d: Druh) -> usize {
        self.priecinky.first().map_or(0, |p| p.pocty[d.index()] as usize)
    }

    /// Zariadenie nemá žiadne médiá.
    pub fn je_prazdny(&self) -> bool {
        self.subory.is_empty()
    }

    /// Identifikátor priečinka (pre obrazovku) podľa cesty vzhľadom na koreň.
    pub fn priecinok_podla(&self, najdi: impl Fn(&Path) -> bool) -> Option<u32> {
        self.priecinky.iter().position(|p| najdi(&p.cesta)).map(|i| i as u32 | BIT_PRIECINKA)
    }

    /// Identifikátor súboru podľa cesty vzhľadom na koreň (skúšky).
    #[cfg(test)]
    pub fn subor_podla(&self, najdi: impl Fn(&Path) -> bool) -> Option<u32> {
        self.subory.iter().position(|s| najdi(&s.cesta)).map(|i| i as u32)
    }

    fn priame(&self, priecinok: u32, d: Option<Druh>) -> Vec<u32> {
        self.priecinky.get(priecinok as usize).map_or_else(Vec::new, |p| {
            p.subory
                .iter()
                .copied()
                .filter(|s| d.is_none_or(|d| self.subory[*s as usize].druh == d))
                .collect()
        })
    }

    fn zaciatok(&self, d: Druh) -> Zaciatok {
        let albumy: Vec<u32> = (1..self.priecinky.len() as u32)
            .filter(|i| self.priecinky[*i as usize].subory.iter().any(|s| self.subory[*s as usize].druh == d))
            .collect();
        let v_koreni = self.priame(0, Some(d));
        match albumy.as_slice() {
            [jediny] if v_koreni.is_empty() => Zaciatok::Subory(self.priame(*jediny, Some(d))),
            [] => Zaciatok::Subory(v_koreni),
            _ => Zaciatok::Albumy(albumy, v_koreni),
        }
    }

    /// Súbory zoznamu v poradí na obrazovke (bez priečinkov) – zoznam skladieb na prehrávanie a poradie fotiek.
    pub fn subory_zoznamu(&self, zalozka: Zalozka, priecinok: Option<u32>, zoradenie: Zoradenie) -> Vec<u32> {
        let d = Druh::zalozky(zalozka);
        let mut s = match (d, priecinok) {
            (Some(d), None) => match self.zaciatok(d) {
                Zaciatok::Albumy(_, v_koreni) => v_koreni,
                Zaciatok::Subory(s) => s,
            },
            (d, Some(p)) => self.priame(p & !BIT_PRIECINKA, d),
            (None, None) => self.priame(0, None),
        };
        self.zorad_subory(&mut s, zoradenie);
        s
    }

    fn zorad_subory(&self, s: &mut [u32], zoradenie: Zoradenie) {
        match zoradenie {
            Zoradenie::Nazov => s.sort_by_cached_key(|i| (kluc_mena(&self.subory[*i as usize].nazov), *i)),
            Zoradenie::Datum => s.sort_by_cached_key(|i| {
                let x = &self.subory[*i as usize];
                (std::cmp::Reverse(x.zmeneny), kluc_mena(&x.nazov), *i)
            }),
        }
    }

    /// Najnovší súbor druhu `d` (`None` = ktoréhokoľvek) priamo v priečinku – zoradenie albumov od najnovšieho.
    fn najnovsi(&self, priecinok: u32, d: Option<Druh>) -> i64 {
        self.priame(priecinok, d).iter().map(|s| self.subory[*s as usize].zmeneny).max().unwrap_or(0)
    }

    /// Položky zoznamu pre obrazovku. `priebeh` = pozretá časť videa (pamäť polohy LÝRY), ak ju má.
    pub fn zoznam(
        &self,
        zalozka: Zalozka,
        priecinok: Option<u32>,
        zoradenie: Zoradenie,
        priebeh: &dyn Fn(&Subor) -> Option<f32>,
    ) -> Vec<Polozka> {
        let d = Druh::zalozky(zalozka);
        // priečinky zoznamu: (poradie v prehľade, počet médií)
        let mut priecinky: Vec<(u32, u32)> = match (d, priecinok) {
            (Some(d), None) => match self.zaciatok(d) {
                Zaciatok::Albumy(a, _) => {
                    a.into_iter().map(|i| (i, self.priame(i, Some(d)).len() as u32)).collect()
                }
                Zaciatok::Subory(_) => Vec::new(),
            },
            // album záložky druhu je sploštený – podpriečinky sú vlastné albumy na začiatku záložky
            (Some(_), Some(_)) => Vec::new(),
            (None, p) => {
                let p = p.map_or(0, |p| p & !BIT_PRIECINKA);
                self.priecinky.get(p as usize).map_or_else(Vec::new, |x| {
                    x.deti
                        .iter()
                        .map(|i| (*i, self.priecinky[*i as usize].pocty.iter().sum::<u32>()))
                        .filter(|(_, n)| *n > 0)
                        .collect()
                })
            }
        };
        match zoradenie {
            Zoradenie::Nazov => {
                priecinky.sort_by_cached_key(|(i, _)| (kluc_mena(&self.priecinky[*i as usize].nazov), *i))
            }
            Zoradenie::Datum => priecinky.sort_by_cached_key(|(i, _)| {
                (std::cmp::Reverse(self.najnovsi(*i, d)), kluc_mena(&self.priecinky[*i as usize].nazov), *i)
            }),
        }
        // rovnaké mená albumov (napr. „Leto“ v dvoch rokoch) sa rozlíšia cestou
        let mena: Vec<&str> =
            priecinky.iter().map(|(i, _)| self.priecinky[*i as usize].nazov.as_str()).collect();
        let mut v: Vec<Polozka> = priecinky
            .iter()
            .map(|(i, n)| {
                let p = &self.priecinky[*i as usize];
                let dvakrat = mena.iter().filter(|m| **m == p.nazov).count() > 1;
                Polozka {
                    id: *i | BIT_PRIECINKA,
                    druh: DruhPolozky::Priecinok,
                    nazov: if dvakrat { self.nazov_s_cestou(*i) } else { p.nazov.clone() },
                    pocet: Some(*n),
                    velkost: None,
                    datum: None,
                    priebeh: None,
                    popis: None,
                }
            })
            .collect();
        v.extend(self.subory_zoznamu(zalozka, priecinok, zoradenie).into_iter().map(|i| {
            let s = &self.subory[i as usize];
            Polozka {
                id: i,
                druh: s.druh.polozky(),
                nazov: s.nazov.clone(),
                pocet: None,
                velkost: Some(s.velkost),
                datum: datum(s.zmeneny),
                priebeh: if s.druh == Druh::Video { priebeh(s) } else { None },
                popis: None,
            }
        }));
        v
    }

    /// Meno priečinka s menami nadradených priečinkov („2025 › Leto“).
    fn nazov_s_cestou(&self, i: u32) -> String {
        let mut casti = Vec::new();
        let mut p = Some(i);
        while let Some(x) = p.filter(|x| *x != 0) {
            let pr = &self.priecinky[x as usize];
            casti.push(pr.nazov.clone());
            p = pr.rodic;
        }
        casti.reverse();
        casti.join(" › ")
    }

    /// Meno albumu súboru (priečinok, v ktorom je) – pre obrazovku hudby; koreň = prázdne.
    pub fn album_suboru(&self, id: u32) -> String {
        self.subor(id)
            .and_then(|s| self.priecinky.get(s.priecinok as usize))
            .map(|p| p.nazov.clone())
            .unwrap_or_default()
    }

    /// Čo prehrať tlačidlom Prehrať na priečinku: druh, ktorého je v ňom priamo najviac (pri záložke druhu ten
    /// druh), a jeho súbory v poradí zoznamu.
    pub fn obsah_priecinka(
        &self,
        zalozka: Zalozka,
        id: u32,
        zoradenie: Zoradenie,
    ) -> Option<(Druh, Vec<u32>)> {
        let p = id & !BIT_PRIECINKA;
        let d = match Druh::zalozky(zalozka) {
            Some(d) => d,
            None => Druh::VSETKY
                .into_iter()
                .max_by_key(|d| (self.priame(p, Some(*d)).len(), std::cmp::Reverse(d.index())))?,
        };
        let mut s = self.priame(p, Some(d));
        if s.is_empty() {
            return None;
        }
        self.zorad_subory(&mut s, zoradenie);
        Some((d, s))
    }
}

/// Zariadenie s médiami zo `sysfs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zariadenie {
    /// oddiel (alebo celý disk bez tabuľky oddielov) – meno v `/dev`
    pub oddiel: String,
    pub druh: DruhMiesta,
    /// výrobca, typ a veľkosť na obrazovku („SanDisk Ultra · 32 GB“)
    pub podrobnost: String,
    /// totožnosť zariadenia pre „posledné miesto“ (výrobca, typ, veľkosť, číslo oddielu)
    pub totoznost: String,
}

fn citaj_text(p: &Path) -> Option<String> {
    let t = std::fs::read_to_string(p).ok()?;
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().filter(|c| !c.is_control()).take(40).collect();
    (!t.is_empty()).then_some(t)
}

fn citaj_cislo(p: &Path) -> Option<u64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// Veľkosť na obrazovku tak, ako ju píše výrobca (desiatkové jednotky, najbližšia bežná veľkosť do 7 %): kľúč
/// s 31,2 GB je „32 GB“, disk s 500,1 GB „500 GB“, 1 996 GB „2 TB“; iná veľkosť zaokrúhlená na celé GB.
pub fn velkost_zariadenia(bajtov: u64) -> String {
    const BEZNE_GB: [f64; 25] = [
        1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 120.0, 128.0, 240.0, 250.0, 256.0, 320.0, 480.0, 500.0, 512.0,
        750.0, 1000.0, 1500.0, 2000.0, 3000.0, 4000.0, 5000.0, 6000.0, 8000.0,
    ];
    let gb = bajtov as f64 / 1e9;
    if gb < 0.95 {
        return format!("{:.0} MB", bajtov as f64 / 1e6);
    }
    let najblizsia = BEZNE_GB
        .iter()
        .copied()
        .min_by(|a, b| (gb / a - 1.0).abs().total_cmp(&(gb / b - 1.0).abs()))
        .filter(|b| (gb / b - 1.0).abs() <= 0.07);
    let gb = najblizsia.unwrap_or(gb.round());
    if gb >= 1000.0 && gb % 1000.0 == 0.0 { format!("{:.0} TB", gb / 1000.0) } else { format!("{gb:.0} GB") }
}

/// Zariadenia s médiami podľa `sysfs` (`sys_block` = `/sys/block`): USB kľúče a disky, karty SD. `nosic` = disk,
/// z ktorého krabička beží – nikdy sa neponúkne; vnútorná pamäť eMMC tiež nie. Nič sa nečíta zo zariadení.
pub fn zariadenia_v(sys_block: &Path, nosic: Option<&str>) -> Vec<Zariadenie> {
    let mut disky: Vec<String> = std::fs::read_dir(sys_block)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|m| {
            (m.starts_with("sd") || m.starts_with("mmcblk"))
                && !m.contains("boot")
                && !m.contains("rpmb")
                && m.bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .collect();
    disky.sort();
    let mut v = Vec::new();
    for disk in disky {
        if nosic.is_some_and(|n| n.trim_start_matches("/dev/") == disk) {
            continue;
        }
        let d = sys_block.join(&disk);
        let karta = disk.starts_with("mmcblk");
        // eMMC (typ „MMC“) je vnútorná pamäť krabičky – nikdy; karta bez známeho typu tiež nie
        if karta && citaj_text(&d.join("device/type")).as_deref() != Some("SD") {
            continue;
        }
        let sektorov = citaj_cislo(&d.join("size")).unwrap_or(0);
        if sektorov == 0 {
            continue;
        }
        let vyrobca = if karta {
            citaj_text(&d.join("device/name")).unwrap_or_default()
        } else {
            [citaj_text(&d.join("device/vendor")), citaj_text(&d.join("device/model"))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut oddiely: Vec<(String, u64, u64)> = std::fs::read_dir(&d)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|m| m.starts_with(&disk) && m.len() > disk.len())
            .filter_map(|m| {
                let cislo = citaj_cislo(&d.join(&m).join("partition"))?;
                Some((m.clone(), cislo, citaj_cislo(&d.join(&m).join("size")).unwrap_or(0)))
            })
            .filter(|(_, _, s)| *s >= NAJMENSI_ODDIEL_SEKTOROV)
            .collect();
        oddiely.sort_by_key(|(_, c, _)| *c);
        if oddiely.is_empty() {
            // disk bez tabuľky oddielov (súborový systém cez celé zariadenie)
            oddiely.push((disk.clone(), 0, sektorov));
        }
        let viac = oddiely.len() > 1;
        for (meno, cislo, s) in oddiely {
            let velkost = velkost_zariadenia(s.saturating_mul(512));
            let mut casti: Vec<String> = Vec::new();
            if !vyrobca.is_empty() {
                casti.push(vyrobca.clone());
            }
            casti.push(velkost);
            if viac {
                casti.push(cislo.to_string());
            }
            v.push(Zariadenie {
                oddiel: meno,
                druh: if karta { DruhMiesta::Karta } else { DruhMiesta::Usb },
                podrobnost: casti.join(" · "),
                totoznost: format!(
                    "{}:{vyrobca}:{sektorov}:{cislo}:{s}",
                    if karta { "karta" } else { "usb" }
                ),
            });
        }
    }
    v
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lyra-zdroje-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn subor(koren: &Path, cesta: &str, obsah: &[u8]) {
        let p = koren.join(cesta);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, obsah).unwrap();
    }

    #[test]
    fn h424_druh_suboru_podla_pripony() {
        assert_eq!(druh_suboru("Film.MKV"), Some(Druh::Video));
        assert_eq!(druh_suboru("dovolenka.jpeg"), Some(Druh::Fotka));
        assert_eq!(druh_suboru("pieseň.FLAC"), Some(Druh::Hudba));
        assert_eq!(
            druh_suboru("stare.avi"),
            Some(Druh::Video),
            "nepodporované video sa ukáže (hlásenie pri OK)"
        );
        for nie in [".skryty.jpg", "._IMG_1.jpg", "citaj.txt", "bez_pripony", ".mp3", "titulky.srt"] {
            assert_eq!(druh_suboru(nie), None, "{nie}");
        }
        assert_eq!(nazov_suboru("Škôlka – besiedka.v2.mp4"), "Škôlka – besiedka.v2");
        assert_eq!(nazov_suboru("bez"), "bez");
        // každá prípona patrí práve jednému druhu
        for p in VIDEA.iter().chain(&FOTKY).chain(&HUDBA) {
            let n = [&VIDEA[..], &FOTKY[..], &HUDBA[..]].iter().filter(|z| z.contains(p)).count();
            assert_eq!(n, 1, "{p}");
        }
    }

    #[test]
    fn h424_pekny_nazov_priecinka() {
        assert_eq!(pekny_nazov("Moje najlepšie\n".as_bytes()).as_deref(), Some("Moje najlepšie"));
        assert_eq!(
            pekny_nazov("\u{feff}\r\n  Ľudové piesne \r\ndruhý riadok".as_bytes()).as_deref(),
            Some("Ľudové piesne")
        );
        assert_eq!(pekny_nazov(b""), None);
        assert_eq!(pekny_nazov(b"  \n\t\n"), None);
        assert_eq!(pekny_nazov(&[0xFF, 0xFE, 0x00]), None, "nie UTF-8");
        let dlhy = "á".repeat(500);
        assert_eq!(pekny_nazov(dlhy.as_bytes()).unwrap().chars().count(), NAJVIAC_NAZOV);
        assert_eq!(pekny_nazov(b"a\x07b\x1bc").as_deref(), Some("abc"), "riadiace znaky preč");
    }

    #[test]
    fn h424_pekne_mena_suborov() {
        let m = pekne_mena(
            "a.mp3\t123\tabc\tTichá noc.mp3\tZbor – Tichá noc\nb.jpg\t5\tabc\tPláž (1).JPG\t\nc.mp3\t5\tabc\n\
             \t5\tabc\tBez mena.mp3\t\nd.mp3\tveľa\tabc\tZlá veľkosť.mp3\t\ne.mp3\t5\tabc\t\t  \n\
             f.flac\t5\tabc\tx.flac\ta\u{7}b\r\n",
        );
        let ocakavane: Vec<(&str, &str)> =
            vec![("a.mp3", "Zbor – Tichá noc"), ("b.jpg", "Pláž (1)"), ("f.flac", "ab")];
        assert_eq!(m.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), ocakavane);
        assert!(pekne_mena("").is_empty());
        // dlhý titul sa skráti
        let dlhy = format!("x.mp3\t1\ta\tx.mp3\t{}", "á".repeat(500));
        assert_eq!(pekne_mena(&dlhy)["x.mp3"].chars().count(), NAJVIAC_MENO_SUBORU);
    }

    #[test]
    fn h424_kluc_mena_cisla_podla_hodnoty_a_abeceda() {
        let mut m = vec!["IMG_10", "IMG_2", "img_1", "Čaj", "Cesta", "Zebra", "Žaba", "10 rokov", "9 rokov"];
        m.sort_by_key(|x| kluc_mena(x));
        assert_eq!(m, ["9 rokov", "10 rokov", "Cesta", "Čaj", "img_1", "IMG_2", "IMG_10", "Zebra", "Žaba"]);
        assert_eq!(kluc_mena(""), Vec::new());
        // veľmi dlhé číslo nepretečie
        assert!(!kluc_mena(&"9".repeat(60)).is_empty());
    }

    /// Prehľad kľúča: albumy podľa druhu (sploštené), počty, pekné názvy, skryté a systémové priečinky preč,
    /// zoradenie podľa názvu a od najnovšieho, jediný album rovno ako súbory.
    #[test]
    fn h424_prehlad_zariadenia_a_zoznamy() {
        let d = docasny("prehlad");
        subor(&d, "Dovolenka/IMG_10.jpg", b"x");
        subor(&d, "Dovolenka/IMG_2.jpg", b"xx");
        subor(&d, "Dovolenka/Den 1/IMG_1.JPG", b"x");
        subor(&d, "Dovolenka/Den 1/video.mp4", b"video");
        subor(&d, "Hudba/moje_najlepsie/01.mp3", b"m");
        subor(&d, "Hudba/moje_najlepsie/02.mp3", b"m");
        subor(&d, "Hudba/moje_najlepsie/.nazov", "Moje najlepšie\n".as_bytes());
        subor(&d, "film.mkv", b"film");
        subor(&d, "film.srt", b"titulky");
        subor(&d, ".skryte/tajne.jpg", b"x");
        subor(&d, "System Volume Information/x.jpg", b"x");
        subor(&d, "prazdny/citaj.txt", b"x");
        let ix = prehladaj(&d, &CastPrehladu::cele(), &AtomicBool::new(false));
        assert_eq!((ix.pocet(Druh::Fotka), ix.pocet(Druh::Video), ix.pocet(Druh::Hudba)), (3, 2, 2));
        assert!(!ix.nad_limit && ix.chyby == 0 && !ix.je_prazdny());
        let bez = |_: &Subor| None;
        // Fotky: dva albumy (Dovolenka, Deň 1) – sploštené
        let f = ix.zoznam(Zalozka::Fotky, None, Zoradenie::Nazov, &bez);
        let mena: Vec<(&str, Option<u32>)> = f.iter().map(|p| (p.nazov.as_str(), p.pocet)).collect();
        assert_eq!(mena, [("Den 1", Some(1)), ("Dovolenka", Some(2))]);
        assert!(f.iter().all(|p| p.druh == DruhPolozky::Priecinok && p.id & BIT_PRIECINKA != 0));
        // album Dovolenka: čísla podľa hodnoty
        let dovolenka = f[1].id;
        let v = ix.zoznam(Zalozka::Fotky, Some(dovolenka), Zoradenie::Nazov, &bez);
        assert_eq!(v.iter().map(|p| p.nazov.as_str()).collect::<Vec<_>>(), ["IMG_2", "IMG_10"]);
        assert!(v.iter().all(|p| p.druh == DruhPolozky::Fotka && p.velkost.is_some() && p.datum.is_some()));
        assert_eq!(ix.subory_zoznamu(Zalozka::Fotky, Some(dovolenka), Zoradenie::Nazov).len(), 2);
        // Hudba: jediný album – rovno skladby; album má pekný názov
        let h = ix.zoznam(Zalozka::Hudba, None, Zoradenie::Nazov, &bez);
        assert_eq!(h.iter().map(|p| p.nazov.as_str()).collect::<Vec<_>>(), ["01", "02"]);
        assert_eq!(ix.album_suboru(h[0].id), "Moje najlepšie");
        // Videá: album a súbor v koreni; pozretá časť z pamäte polohy
        let polovica = |s: &Subor| (s.nazov == "film").then_some(0.5);
        let vd = ix.zoznam(Zalozka::Videa, None, Zoradenie::Nazov, &polovica);
        assert_eq!(vd.len(), 2);
        assert_eq!((vd[0].druh, vd[0].nazov.as_str()), (DruhPolozky::Priecinok, "Den 1"));
        assert_eq!((vd[1].nazov.as_str(), vd[1].priebeh), ("film", Some(0.5)));
        // Priečinky: strom, len priečinky s médiami (prázdny, skrytý a systémový nie), potom súbory
        let p = ix.zoznam(Zalozka::Priecinky, None, Zoradenie::Nazov, &bez);
        let mena: Vec<(&str, Option<u32>)> = p.iter().map(|x| (x.nazov.as_str(), x.pocet)).collect();
        assert_eq!(mena, [("Dovolenka", Some(4)), ("Hudba", Some(2)), ("film", None)]);
        let hudba = ix.zoznam(Zalozka::Priecinky, Some(p[1].id), Zoradenie::Nazov, &bez);
        assert_eq!(hudba.iter().map(|x| x.nazov.as_str()).collect::<Vec<_>>(), ["Moje najlepšie"]);
        // tlačidlo Prehrať na priečinku: druh, ktorého je najviac
        let (druh, s) = ix.obsah_priecinka(Zalozka::Priecinky, p[0].id, Zoradenie::Nazov).unwrap();
        assert_eq!((druh, s.len()), (Druh::Fotka, 2));
        assert_eq!(
            ix.obsah_priecinka(Zalozka::Priecinky, p[1].id, Zoradenie::Nazov),
            None,
            "len podpriečinky"
        );
        let (druh, s) = ix.obsah_priecinka(Zalozka::Fotky, dovolenka, Zoradenie::Nazov).unwrap();
        assert_eq!((druh, s.len()), (Druh::Fotka, 2));
        // hľadanie podľa cesty (posledné miesto)
        assert_eq!(ix.priecinok_podla(|c| c == Path::new("Dovolenka")), Some(dovolenka));
        assert!(ix.subor_podla(|c| c == Path::new("film.mkv")).is_some());
        assert_eq!(ix.subor_podla(|c| c == Path::new("nie.mkv")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h424_zoradenie_od_najnovsieho() {
        let d = docasny("datum");
        subor(&d, "a.jpg", b"x");
        subor(&d, "b.jpg", b"x");
        subor(&d, "c.jpg", b"x");
        let cas = |s: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + s);
        for (m, s) in [("a.jpg", 100), ("b.jpg", 300), ("c.jpg", 200)] {
            let f = std::fs::File::options().write(true).open(d.join(m)).unwrap();
            f.set_modified(cas(s)).unwrap();
        }
        let ix = prehladaj(&d, &CastPrehladu::cele(), &AtomicBool::new(false));
        let bez = |_: &Subor| None;
        let mena =
            |z| ix.zoznam(Zalozka::Fotky, None, z, &bez).into_iter().map(|p| p.nazov).collect::<Vec<_>>();
        assert_eq!(mena(Zoradenie::Nazov), ["a", "b", "c"]);
        assert_eq!(mena(Zoradenie::Datum), ["b", "c", "a"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Médiá v krabičke: rodinný album je album s menom v jazyku, priečinky nahrávania sú albumy s pekným názvom,
    /// v priečinku hudby sa fotky neberú; rovnaké mená albumov sa rozlíšia cestou.
    #[test]
    fn h424_kniznica_krabicky() {
        let d = docasny("kniznica");
        subor(&d, "ORCHIDEA/ALBUM/rodina.jpg", b"x");
        subor(&d, "ORCHIDEA/ALBUM/2024/leto.jpg", b"x");
        subor(&d, "ORCHIDEA/FOTKY/svadba_2025/01.jpg", b"x");
        subor(&d, "ORCHIDEA/FOTKY/svadba_2025/.nazov", "Svadba 2025".as_bytes());
        subor(&d, "ORCHIDEA/HUDBA/moje_najlepsie/a.mp3", b"x");
        subor(&d, "ORCHIDEA/HUDBA/moje_najlepsie/b_2.mp3", b"x");
        // pekné mená súborov (H429): titul zo značiek, pôvodné meno, riadok bez mien, zlý riadok, cudzí súbor
        subor(
            &d,
            "ORCHIDEA/HUDBA/moje_najlepsie/.nazvy",
            "a.mp3\t1\t0123456789abcdef\tTichá noc.mp3\tZbor – Tichá noc\nb_2.mp3\t1\tfedcba9876543210\tŽltý kôň.mp3\t\n\
             obal.jpg\t1\t00\t\t\nzle\tx\t00\tZlé\t\nnie_je.mp3\t1\t00\tNie je.mp3\t\n"
                .as_bytes(),
        );
        subor(&d, "ORCHIDEA/HUDBA/moje_najlepsie/obal.jpg", b"x");
        subor(&d, "ORCHIDEA/HUDBA/moje_najlepsie/.nazov", "Moje najlepšie".as_bytes());
        subor(&d, "ORCHIDEA/HUDBA/koledy/b.flac", b"x");
        subor(&d, "ORCHIDEA/PAMAT/PLAGATY/0/abc.jpg", b"x");
        let ix = prehladaj(&d, &casti_kniznice(Jazyk::Sk), &AtomicBool::new(false));
        assert_eq!((ix.pocet(Druh::Fotka), ix.pocet(Druh::Hudba), ix.pocet(Druh::Video)), (3, 3, 0));
        let bez = |_: &Subor| None;
        let f = ix.zoznam(Zalozka::Fotky, None, Zoradenie::Nazov, &bez);
        let mena: Vec<&str> = f.iter().map(|p| p.nazov.as_str()).collect();
        assert_eq!(mena, ["2024", "Rodinný album", "Svadba 2025"]);
        let h = ix.zoznam(Zalozka::Hudba, None, Zoradenie::Nazov, &bez);
        let mena: Vec<(&str, Option<u32>)> = h.iter().map(|p| (p.nazov.as_str(), p.pocet)).collect();
        assert_eq!(mena, [("koledy", Some(1)), ("Moje najlepšie", Some(2))]);
        // skladby majú pekné mená zo súboru `.nazvy` (titul, inak pôvodné meno bez prípony) a radia sa podľa nich;
        // cesta súboru je meno na disku vzhľadom na koreň oddielu (čítanie z karty)
        let moje = ix.zoznam(Zalozka::Hudba, Some(h[1].id), Zoradenie::Nazov, &bez);
        assert_eq!(
            moje.iter().map(|p| p.nazov.as_str()).collect::<Vec<_>>(),
            ["Zbor – Tichá noc", "Žltý kôň"]
        );
        assert_eq!(ix.subor(moje[0].id).unwrap().cesta, Path::new("ORCHIDEA/HUDBA/moje_najlepsie/a.mp3"));
        assert_eq!(ix.subor(moje[1].id).unwrap().cesta, Path::new("ORCHIDEA/HUDBA/moje_najlepsie/b_2.mp3"));
        // súbor bez riadka v `.nazvy` sa ukáže menom na disku
        let koledy = ix.zoznam(Zalozka::Hudba, Some(h[0].id), Zoradenie::Nazov, &bez);
        assert_eq!(koledy[0].nazov, "b");
        // v češtine a angličtine má rodinný album meno v jazyku
        let cs = prehladaj(&d, &casti_kniznice(Jazyk::Cs), &AtomicBool::new(false));
        assert!(
            cs.zoznam(Zalozka::Fotky, None, Zoradenie::Nazov, &bez)
                .iter()
                .any(|p| p.nazov == "Rodinné album")
        );
        // prázdna knižnica (priečinky nie sú) nie je chyba
        let prazdna = docasny("kniznica-prazdna");
        let ix = prehladaj(&prazdna, &casti_kniznice(Jazyk::En), &AtomicBool::new(false));
        assert!(ix.je_prazdny() && ix.chyby == 0);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&prazdna);
    }

    #[test]
    fn h424_rovnake_mena_albumov_s_cestou() {
        let d = docasny("rovnake");
        subor(&d, "2024/Leto/a.jpg", b"x");
        subor(&d, "2025/Leto/b.jpg", b"x");
        subor(&d, "Zima/c.jpg", b"x");
        let ix = prehladaj(&d, &CastPrehladu::cele(), &AtomicBool::new(false));
        let f = ix.zoznam(Zalozka::Fotky, None, Zoradenie::Nazov, &|_| None);
        let mena: Vec<&str> = f.iter().map(|p| p.nazov.as_str()).collect();
        assert_eq!(mena, ["2024 › Leto", "2025 › Leto", "Zima"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn h424_prehlad_ma_limity_a_da_sa_prerusit() {
        let d = docasny("limity");
        // hĺbka nad limit sa neprehľadáva
        let mut hlboko = String::new();
        for i in 0..NAJVIAC_HLBKA + 3 {
            hlboko.push_str(&format!("p{i}/"));
        }
        subor(&d, &format!("{hlboko}hlboko.jpg"), b"x");
        subor(&d, "plytko.jpg", b"x");
        let ix = prehladaj(&d, &CastPrehladu::cele(), &AtomicBool::new(false));
        assert_eq!(ix.pocet(Druh::Fotka), 1);
        // prerušené hneď: nič
        let ix = prehladaj(&d, &CastPrehladu::cele(), &AtomicBool::new(true));
        assert!(ix.je_prazdny());
        // zariadenie, ktoré nie je (odpojené), dá prázdny prehľad bez pádu
        let ix = prehladaj(&d.join("nie-je"), &CastPrehladu::cele(), &AtomicBool::new(false));
        assert!(ix.je_prazdny());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Zariadenia zo `sysfs`: USB kľúč s oddielom, disk bez tabuľky, karta SD; nosič systému, eMMC, čítačka bez
    /// karty a malý zavádzací oddiel sa neponúknu.
    #[test]
    fn h424_zariadenia_zo_sysfs() {
        let s = docasny("sysfs");
        let zapis = |cesta: &str, t: &str| subor(&s, cesta, t.as_bytes());
        // sda: nosič systému (USB kľúč ORCHIDEA)
        zapis("sda/size", "60000000\n");
        zapis("sda/sda1/partition", "1\n");
        zapis("sda/sda1/size", "8000000\n");
        // sdb: kľúč 32 GB s jedným oddielom a malým zavádzacím
        zapis("sdb/size", "61000000\n");
        zapis("sdb/device/vendor", "SanDisk \n");
        zapis("sdb/device/model", "Ultra   Fit\n");
        zapis("sdb/sdb1/partition", "1\n");
        zapis("sdb/sdb1/size", "2048\n");
        zapis("sdb/sdb2/partition", "2\n");
        zapis("sdb/sdb2/size", "60900000\n");
        // sdc: disk bez tabuľky oddielov
        zapis("sdc/size", "3900000000\n");
        zapis("sdc/device/model", "Elements\n");
        // sdd: čítačka kariet bez karty
        zapis("sdd/size", "0\n");
        // mmcblk0: eMMC s oddielmi boot (vnútorná pamäť) – nikdy
        zapis("mmcblk0/size", "30000000\n");
        zapis("mmcblk0/device/type", "MMC\n");
        zapis("mmcblk0/mmcblk0p1/partition", "1\n");
        zapis("mmcblk0/mmcblk0p1/size", "20000000\n");
        zapis("mmcblk0boot0/size", "8192\n");
        // mmcblk1: karta SD 64 GB
        zapis("mmcblk1/size", "124000000\n");
        zapis("mmcblk1/device/type", "SD\n");
        zapis("mmcblk1/device/name", "SC64G\n");
        zapis("mmcblk1/mmcblk1p1/partition", "1\n");
        zapis("mmcblk1/mmcblk1p1/size", "123900000\n");
        let z = zariadenia_v(&s, Some("sda"));
        let prehlad: Vec<(&str, DruhMiesta, &str)> =
            z.iter().map(|x| (x.oddiel.as_str(), x.druh, x.podrobnost.as_str())).collect();
        assert_eq!(
            prehlad,
            [
                ("mmcblk1p1", DruhMiesta::Karta, "SC64G · 64 GB"),
                ("sdb2", DruhMiesta::Usb, "SanDisk Ultra Fit · 32 GB"),
                ("sdc", DruhMiesta::Usb, "Elements · 2 TB"),
            ]
        );
        // totožnosť je stála a rozlišuje zariadenia
        assert_eq!(zariadenia_v(&s, Some("/dev/sda")), z);
        assert_ne!(z[1].totoznost, z[2].totoznost);
        // bez známeho nosiča sa ponúkne aj sda (nosič sa hľadá inde – tu len že eMMC nikdy)
        assert!(zariadenia_v(&s, None).iter().all(|x| !x.oddiel.starts_with("mmcblk0")));
        assert_eq!(velkost_zariadenia(500_107_862_016), "500 GB");
        assert_eq!(velkost_zariadenia(15_931_539_456), "16 GB");
        assert_eq!(velkost_zariadenia(1_500_301_910_016), "1500 GB");
        assert_eq!(velkost_zariadenia(4_000_787_030_016), "4 TB");
        assert_eq!(velkost_zariadenia(90_000_000_000), "90 GB", "nie bežná veľkosť – zaokrúhlená");
        assert_eq!(velkost_zariadenia(512_000_000), "512 MB");
        let _ = std::fs::remove_dir_all(&s);
    }
}
