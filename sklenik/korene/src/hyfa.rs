//! **H306 (18. 12. 2026) – súbor `HYFA.TXT` a koordinácia Hýfy cez zberač.** Vlastník pravidlá pre Hýfu (AI agent
//! v krabičke, H308) a pre internet domácnosti píše do jedného textového súboru `HYFA.TXT` v priečinku vedľa
//! priečinka meraní na PC. Spoločné pre zberač (PC, server) aj KLÍČ krabičky.
//!
//! ```text
//! PC  <priečinok meraní>\..\HYFA.TXT                       (zdroj pravdy – vlastník; ≤ 16 KiB, UTF-8)
//!      │ zberač na PC: hyfa-odtlacok, pri inom odtlačku hyfa-nastav (len server prijme)
//!      ▼
//! server zberača: posledný súbor v slotoch `hyfa-1|2` (mimo zrkadleného stromu)
//!      │ krabička (proces 1, raz za 2 min; H334: každá TV krabička, aj bez Hýfy): ziadost=hyfa, hyfa=0|1
//!      │ (1 = Hýfa v plnom režime), film=0|1, film_clovek=0|1, rezim=vypnuta|sledovanie|plna
//!      ▼ odpoveď = POKYN (text kľúč=hodnota): okno prednosti, merania, smie_film (koordinácia), kvalita,
//!        hyfa_rezim (H334 – Hýfa na diaľku podľa čísla krabičky) …
//! krabička: /run/sklenik/hyfa/pokyn.txt → `hyfa::nastavenie()` (brána klávesov Hýfy)
//! ```
//!
//! **Formát `HYFA.TXT`** (riadok `kľúč=hodnota`, `#` poznámka, prázdne riadky sa preskočia):
//!
//! ```text
//! internet_prednost=17:00-23:00
//! filmy_naraz_najviac=1
//! bez_4k_v_case_prednosti=ano
//! obdobie=sviatky
//! navrat_do_prace=2027-01-07
//! merania=01:30,03:30,05:00,10:30,15:30,21:30
//! internet_zmluva_mbs=
//! prikaz=filmy_naraz_najviac=1; plati_do=2026-12-20 23:00
//! prikaz=rezerva_domacnost=60Mb/s; plati_kym=nocne_meranie_hotove
//! prikaz=rezerva_domacnost=30Mb/s; plati_od=2026-12-21 08:00; plati_do=2026-12-21 15:30
//! hyfa_krabicky=02,03:sledovanie,04:sledovanie,05,06
//! ```
//!
//! Chýbajúci súbor = predvolené hodnoty; chybný riadok sa preskočí a jeho popis ide do [`Nastavenie::chyby`]
//! (zberač ho zapíše do denníka). **Príkaz vyššej sily** (`prikaz=`) má prednosť pred ostatnými riadkami, začne
//! platiť časom `plati_od` (H334 – príkaz sa dá zapísať vopred, chýba = hneď) a skončí časom `plati_do` alebo
//! udalosťou `plati_kym`.
//!
//! **H334 – Hýfa na diaľku** (`hyfa_krabicky=`): čísla krabičiek zo zoznamu zariadení zberača (`_zariadenia.txt`,
//! MAC → číslo), pri čísle voliteľne `:sledovanie` (Hýfa len sleduje a hlási – žiadne skúšobné filmy ani scenáre)
//! alebo `:plna` (predvolené); **H488** `:robot` (robot na meranie – typický deň) a `:robot-skuska` (krátka skúška,
//! asi hodina po zapnutí), aby sa kvôli meraniu nemenila karta krabičky. Zberač z čísla krabičky, ktorá sa pýta, vypočíta [`RezimHyfy`] a pošle ho v pokyne
//! ([`Pokyn::hyfa_rezim`]); KLÍČ krabičky Hýfu spustí alebo zastaví. Krabička, ktorá v zozname nie je, má Hýfu
//! vypnutú na diaľku – `hyfa=ano` na karte platí ďalej a **`hyfa=nie` na karte má vždy prednosť** (miestne veto).
//! Chýba riadok = na diaľku sa nič nezapína (len karta). Chybný riadok sa celý preskočí (bezpečná strana: Hýfa
//! na diaľku vypnutá).
//!
//! **Kalendár** ([`druh_dna`], [`obdobie`], [`cast_dna`]): víkend = sobota, nedeľa a dni pracovného pokoja SR
//! podľa zákona č. 241/1993 Z. z. (znenie od 29. 10. 2026; Vianoce 24.–26. 12. sem nepatria – to je obdobie
//! `sviatky`); obdobie `sviatky` od 23. 12. automaticky, koniec dňom `navrat_do_prace` (inak 7. 1.).

/// Súbor vlastníka (meno bez ohľadu na veľkosť písmen – Windows).
pub const SUBOR: &str = "HYFA.TXT";
/// Najväčší súbor.
pub const NAJVIAC: usize = 16 << 10;
/// Krabička → zberač: pokyn pre Hýfu (polia `hyfa`, `film`); odpoveď = text [`Pokyn`].
pub const ZIADOST: &str = "hyfa";
/// PC → server: odtlačok súboru na serveri (odpoveď `ok odtlacok=<hex>`).
pub const ZIADOST_ODTLACOK: &str = "hyfa-odtlacok";
/// PC → server: nový súbor v obsahu správy (odpoveď `ok odtlacok=<hex>`).
pub const ZIADOST_NASTAV: &str = "hyfa-nastav";
/// PC ↔ server: ohlásenie merania internetu (pole `meria=pc|07`, `trvanie_s`) – merania sa neprekrývajú.
pub const ZIADOST_MERANIE: &str = "internet-meranie";
/// Sloty servera (`hyfa-1|2`).
pub const SLOT: &str = "hyfa";
const ZNACKA: &[u8; 4] = b"OHY1";

/// Predvolené časy meraní internetu (minúty dňa): 01:30, 03:30, 05:00, 10:30, 15:30, 21:30.
pub const PREDVOLENE_MERANIA: [u32; 6] = [90, 210, 300, 630, 930, 1290];
/// Predvolené okno prednosti domácnosti 17:00–23:00.
pub const PREDVOLENA_PREDNOST: (u32, u32) = (17 * 60, 23 * 60);
/// Krabičky nesťahujú od minúty pred meraním do 3 min po ňom (07 meria v čase merania, PC o minútu neskôr).
pub const PAUZA_PRED_MIN: u32 = 1;
pub const PAUZA_PO_MIN: u32 = 3;
/// Najviac MB jedného merania (strop dát – 20 s pri gigabite by bolo 2,5 GB).
pub const PREDVOLENE_NAJVIAC_MB: u32 = 600;

// ---------------------------------------------------------------------------------------------------------------
// Súbor (zápis PC → server)
// ---------------------------------------------------------------------------------------------------------------

/// Obsah `HYFA.TXT` (`None` = súbor nie je). `Debug` bez obsahu.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Subor {
    pub text: Option<String>,
}

impl std::fmt::Debug for Subor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Subor({})", self.popis())
    }
}

impl Subor {
    /// Zápis: značka, 0 (súbor nie je) alebo 1 a text.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        match &self.text {
            None => v.push(0),
            Some(t) => {
                v.push(1);
                v.extend_from_slice(t.as_bytes());
            }
        }
        v
    }

    pub fn z_bajtov(d: &[u8]) -> Result<Subor, &'static str> {
        let z = d.strip_prefix(ZNACKA.as_slice()).ok_or("HYFA.TXT bez značky")?;
        match z.split_first() {
            Some((&0, [])) => Ok(Subor { text: None }),
            Some((&1, t)) => Ok(Subor { text: Some(over_text(t)?) }),
            _ => Err("HYFA.TXT je neúplný"),
        }
    }

    pub fn odtlacok(&self) -> String {
        crate::domov::odtlacok(&self.do_bajtov())
    }

    pub fn popis(&self) -> String {
        match &self.text {
            Some(t) => format!("súbor {} B", t.len()),
            None => "súbor nie je (predvolené hodnoty)".into(),
        }
    }
}

fn over_text(d: &[u8]) -> Result<String, &'static str> {
    if d.len() > NAJVIAC {
        return Err("súbor je väčší ako 16 KiB");
    }
    String::from_utf8(d.to_vec()).map_err(|_| "súbor nie je v kódovaní UTF-8 (uložte ho ako UTF-8)")
}

/// Cesta k `HYFA.TXT` vedľa priečinka meraní (`koren` = priečinok meraní; meno bez ohľadu na veľkosť písmen).
pub fn cesta_vedla(koren: &std::path::Path) -> Option<std::path::PathBuf> {
    let rodic = koren.parent()?;
    crate::domov::najdi_subor(rodic, SUBOR)
}

/// **PC:** súbor vedľa priečinka meraní a dôvod odmietnutia (odmietnutý = „súbor nie je“).
pub fn zo_suboru(koren: &std::path::Path) -> (Subor, Option<&'static str>) {
    let Some(c) = cesta_vedla(koren) else { return (Subor::default(), None) };
    match crate::domov::citaj_subor_najviac(&c, NAJVIAC)
        .map_err(|_| "súbor sa nedá prečítať")
        .and_then(|b| over_text(&b))
    {
        Ok(t) => (Subor { text: Some(t) }, None),
        Err(e) => (Subor::default(), Some(e)),
    }
}

/// **PC:** podpis súboru (cesta, veľkosť, čas zmeny) – rovnaký = bez čítania.
pub fn podpis(koren: &std::path::Path) -> Option<(String, u64, u128)> {
    let c = cesta_vedla(koren)?;
    let md = std::fs::metadata(&c).ok()?;
    let cas = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |t| t.as_nanos());
    Some((c.to_string_lossy().to_string(), md.len(), cas))
}

/// Posledný súbor zo slotov [`SLOT`] v priečinku `d` (server).
pub fn citaj_slot(d: &std::path::Path) -> Option<Subor> {
    Subor::z_bajtov(&crate::domov::citaj_slot_zapisu(d, SLOT)?).ok()
}

/// Uloží súbor do staršieho slotu [`SLOT`] v priečinku `d` (server).
pub fn uloz_slot(d: &std::path::Path, s: &Subor) -> std::io::Result<()> {
    crate::domov::uloz_slot_zapisu(d, SLOT, &s.do_bajtov())
}

// ---------------------------------------------------------------------------------------------------------------
// Rozbor HYFA.TXT
// ---------------------------------------------------------------------------------------------------------------

/// Dátum (rok, mesiac, deň).
pub type Datum = (i32, u32, u32);

/// Obdobie roka pre štatistiku a výpočet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Obdobie {
    Bezne,
    Sviatky,
}

impl Obdobie {
    pub fn meno(self) -> &'static str {
        match self {
            Obdobie::Bezne => "bezne",
            Obdobie::Sviatky => "sviatky",
        }
    }
    pub fn z_mena(t: &str) -> Option<Obdobie> {
        match t.trim() {
            "bezne" | "bežné" | "bezny" => Some(Obdobie::Bezne),
            "sviatky" => Some(Obdobie::Sviatky),
            _ => None,
        }
    }
}

/// Druh dňa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DruhDna {
    Pracovny,
    Vikend,
}

impl DruhDna {
    pub fn meno(self) -> &'static str {
        match self {
            DruhDna::Pracovny => "pracovny",
            DruhDna::Vikend => "vikend",
        }
    }
}

/// Časť dňa: noc 23:00–07:00, deň 07:00–17:00, večer 17:00–23:00 (pevné hranice – štatistika sa nemení so
/// zmenou okna prednosti).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CastDna {
    Noc,
    Den,
    Vecer,
}

impl CastDna {
    pub fn meno(self) -> &'static str {
        match self {
            CastDna::Noc => "noc",
            CastDna::Den => "den",
            CastDna::Vecer => "vecer",
        }
    }
}

pub fn cast_dna(minuta_dna: u32) -> CastDna {
    match minuta_dna % 1440 {
        420..1020 => CastDna::Den,
        1020..1380 => CastDna::Vecer,
        _ => CastDna::Noc,
    }
}

/// **H334:** režim Hýfy na krabičke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RezimHyfy {
    /// Hýfa nebeží
    Vypnuta,
    /// Hýfa beží, len sleduje a hlási – žiadne skúšobné filmy ani scenáre (žiadny kláves)
    Sledovanie,
    /// Hýfa beží a smie púšťať skúšobné filmy (v rámci koordinácie zberača)
    Plna,
    /// **H488:** robot na meranie (ako `robot_meranie=ano` na karte) – typický deň domácnosti v Kinovni
    Robot,
    /// **H488:** krátka skúška robota (ako `robot_rozvrh=skuska`) – raz po zapnutí, asi hodina, potom pohotovosť
    RobotSkuska,
}

impl RezimHyfy {
    pub fn meno(self) -> &'static str {
        match self {
            RezimHyfy::Vypnuta => "vypnuta",
            RezimHyfy::Sledovanie => "sledovanie",
            RezimHyfy::Plna => "plna",
            RezimHyfy::Robot => "robot",
            RezimHyfy::RobotSkuska => "robot-skuska",
        }
    }

    pub fn z_mena(t: &str) -> Option<RezimHyfy> {
        match t.trim() {
            "vypnuta" | "vypnutá" => Some(RezimHyfy::Vypnuta),
            "sledovanie" => Some(RezimHyfy::Sledovanie),
            "plna" | "plná" => Some(RezimHyfy::Plna),
            "robot" => Some(RezimHyfy::Robot),
            "robot-skuska" | "robot-skúška" => Some(RezimHyfy::RobotSkuska),
            _ => None,
        }
    }
}

/// **H334:** `02,03:sledovanie,04:sledovanie,05,06` → čísla a režimy (prázdna hodnota = nikto). Chybná položka,
/// neznámy režim alebo opakované číslo = chyba celého riadku.
pub fn hyfa_krabicky(t: &str) -> Option<Vec<(u32, RezimHyfy)>> {
    let mut v: Vec<(u32, RezimHyfy)> = Vec::new();
    for p in t.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (c, r) = p.split_once(':').unwrap_or((p, "plna"));
        let c = c.trim();
        if c.is_empty() || c.len() > 3 || !c.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let c: u32 = c.parse().ok().filter(|c| *c > 0)?;
        let r = RezimHyfy::z_mena(r).filter(|r| *r != RezimHyfy::Vypnuta)?;
        if v.iter().any(|(x, _)| *x == c) || v.len() >= 64 {
            return None;
        }
        v.push((c, r));
    }
    Some(v)
}

/// Zmena, ktorú prikazuje príkaz vyššej sily.
#[derive(Debug, Clone, PartialEq)]
pub enum Zmena {
    /// najviac toľko filmov naraz **celý deň**, kým príkaz platí
    FilmyNarazNajviac(u32),
    /// rezerva pre domácnosť v Mb/s
    RezervaDomacnost(f64),
    Bez4k(bool),
    InternetPrednost((u32, u32)),
}

/// Príkaz vyššej sily (`prikaz=…`).
#[derive(Debug, Clone, PartialEq)]
pub struct Prikaz {
    pub zmena: Zmena,
    /// **H334:** platí od (miestny dátum a minúta dňa; chýba = hneď) – príkaz zapísaný vopred
    pub plati_od: Option<(Datum, u32)>,
    /// platí do (miestny dátum a minúta dňa)
    pub plati_do: Option<(Datum, u32)>,
    /// platí, kým nenastane udalosť (dnes len [`UDALOST_NOCNE_MERANIE`])
    pub plati_kym: Option<String>,
    /// pôvodný text (kľúč v pamäti zberača – kedy sa príkaz objavil)
    pub text: String,
}

/// Udalosť `plati_kym`: prvé úspešné nočné meranie internetu (00:00–07:00) po tom, čo zberač príkaz dostal.
pub const UDALOST_NOCNE_MERANIE: &str = "nocne_meranie_hotove";

/// Nastavenie z `HYFA.TXT`.
#[derive(Debug, Clone, PartialEq)]
pub struct Nastavenie {
    pub internet_prednost: (u32, u32),
    /// v okne prednosti najviac toľko krabičiek s filmom naraz (koordinácia zberačom)
    pub filmy_naraz_najviac: u32,
    pub bez_4k_v_case_prednosti: bool,
    /// výslovné obdobie (prepíše automatické)
    pub obdobie: Option<Obdobie>,
    /// koniec obdobia `sviatky` (prvý pracovný deň)
    pub navrat_do_prace: Option<Datum>,
    pub merania: Vec<u32>,
    pub internet_zmluva_mbs: Option<f64>,
    /// rezerva pre domácnosť v Mb/s (inak max(40 %, 30 Mb/s) kapacity)
    pub rezerva_domacnost_mbs: Option<f64>,
    pub meranie_najviac_mb: u32,
    pub prikazy: Vec<Prikaz>,
    /// **H334:** Hýfa na diaľku – čísla krabičiek a režim (`None` = riadok `hyfa_krabicky=` chýba – len karta)
    pub hyfa_krabicky: Option<Vec<(u32, RezimHyfy)>>,
    /// chybné riadky (popis bez obsahu súkromných údajov – len číslo riadku a kľúč)
    pub chyby: Vec<String>,
}

impl Default for Nastavenie {
    fn default() -> Nastavenie {
        Nastavenie {
            internet_prednost: PREDVOLENA_PREDNOST,
            filmy_naraz_najviac: 1,
            bez_4k_v_case_prednosti: true,
            obdobie: None,
            navrat_do_prace: None,
            merania: PREDVOLENE_MERANIA.to_vec(),
            internet_zmluva_mbs: None,
            rezerva_domacnost_mbs: None,
            meranie_najviac_mb: PREDVOLENE_NAJVIAC_MB,
            prikazy: Vec::new(),
            hyfa_krabicky: None,
            chyby: Vec::new(),
        }
    }
}

/// `HH:MM` → minúta dňa.
pub fn hhmm(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h <= 24 && m < 60 && h * 60 + m <= 1440).then_some(h * 60 + m)
}

/// Minúta dňa → `HH:MM`.
pub fn do_hhmm(m: u32) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// `HH:MM-HH:MM` → (od, do) v minútach dňa.
pub fn okno(t: &str) -> Option<(u32, u32)> {
    let (a, b) = t.split_once('-')?;
    let (a, b) = (hhmm(a)?, hhmm(b)?);
    (a < 1440 && a != b % 1440).then_some((a, b))
}

/// `RRRR-MM-DD` → dátum.
pub fn datum(t: &str) -> Option<Datum> {
    let mut c = t.trim().split('-');
    let r: i32 = c.next()?.parse().ok()?;
    let m: u32 = c.next()?.parse().ok()?;
    let d: u32 = c.next()?.parse().ok()?;
    (c.next().is_none() && (2000..3000).contains(&r) && (1..=12).contains(&m) && (1..=31).contains(&d))
        .then_some((r, m, d))
}

fn ano_nie(t: &str) -> Option<bool> {
    match t.trim() {
        "ano" | "áno" | "1" => Some(true),
        "nie" | "0" => Some(false),
        _ => None,
    }
}

/// `60Mb/s`, `60 Mb/s`, `60` → 60,0.
fn mbs(t: &str) -> Option<f64> {
    let t = t.trim();
    let t = t
        .strip_suffix("Mb/s")
        .or_else(|| t.strip_suffix("mb/s"))
        .or_else(|| t.strip_suffix("Mbit/s"))
        .unwrap_or(t);
    t.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)
}

fn zmena(k: &str, v: &str) -> Option<Zmena> {
    match k.trim() {
        "filmy_naraz_najviac" => v.trim().parse().ok().filter(|n| *n <= 32).map(Zmena::FilmyNarazNajviac),
        "rezerva_domacnost" => mbs(v).map(Zmena::RezervaDomacnost),
        "bez_4k_v_case_prednosti" => ano_nie(v).map(Zmena::Bez4k),
        "internet_prednost" => okno(v).map(Zmena::InternetPrednost),
        _ => None,
    }
}

fn prikaz(t: &str) -> Result<Prikaz, &'static str> {
    let mut casti = t.split(';');
    let (k, v) = casti.next().and_then(|p| p.split_once('=')).ok_or("príkaz bez kľúč=hodnota")?;
    let zmena = zmena(k, v).ok_or("neznámy alebo chybný príkaz")?;
    let mut p = Prikaz { zmena, plati_od: None, plati_do: None, plati_kym: None, text: t.trim().to_string() };
    for c in casti {
        let Some((k, v)) = c.split_once('=') else {
            if c.trim().is_empty() {
                continue;
            }
            return Err("platnosť príkazu bez kľúč=hodnota");
        };
        match k.trim() {
            "plati_do" => {
                let v = v.trim();
                let (d, h) = v.split_once(' ').unwrap_or((v, "23:59"));
                p.plati_do =
                    Some((datum(d).ok_or("chybný dátum plati_do")?, hhmm(h).ok_or("chybný čas plati_do")?));
            }
            // H334: začiatok platnosti (len dátum = od polnoci)
            "plati_od" => {
                let v = v.trim();
                let (d, h) = v.split_once(' ').unwrap_or((v, "00:00"));
                p.plati_od =
                    Some((datum(d).ok_or("chybný dátum plati_od")?, hhmm(h).ok_or("chybný čas plati_od")?));
            }
            "plati_kym" => {
                if v.trim() != UDALOST_NOCNE_MERANIE {
                    return Err("neznáma udalosť plati_kym");
                }
                p.plati_kym = Some(v.trim().to_string());
            }
            _ => return Err("neznáma platnosť príkazu"),
        }
    }
    if let (Some(od), Some(do_)) = (p.plati_od, p.plati_do)
        && od >= do_
    {
        return Err("plati_od nie je pred plati_do");
    }
    Ok(p)
}

impl Nastavenie {
    /// Rozbor textu; chybné riadky sa preskočia (popis v [`Nastavenie::chyby`]).
    pub fn z_textu(t: &str) -> Nastavenie {
        let mut n = Nastavenie::default();
        for (i, r) in t.trim_start_matches('\u{feff}').lines().enumerate() {
            let r = r.split_once('#').map_or(r, |(a, _)| a).trim();
            if r.is_empty() {
                continue;
            }
            let c = i + 1;
            let Some((k, v)) = r.split_once('=') else {
                n.chyby.push(format!("riadok {c}: chýba „=“"));
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let ok = match k {
                "internet_prednost" => okno(v).map(|o| n.internet_prednost = o).is_some(),
                "filmy_naraz_najviac" => {
                    v.parse::<u32>().ok().filter(|x| *x <= 32).map(|x| n.filmy_naraz_najviac = x).is_some()
                }
                "bez_4k_v_case_prednosti" => ano_nie(v).map(|x| n.bez_4k_v_case_prednosti = x).is_some(),
                "obdobie" => v.is_empty() || Obdobie::z_mena(v).map(|o| n.obdobie = Some(o)).is_some(),
                "navrat_do_prace" => v.is_empty() || datum(v).map(|d| n.navrat_do_prace = Some(d)).is_some(),
                "merania" => {
                    let m: Option<Vec<u32>> = v
                        .split(',')
                        .filter(|x| !x.trim().is_empty())
                        .map(|x| hhmm(x).filter(|m| *m < 1440))
                        .collect();
                    match m {
                        Some(mut m) if m.len() <= 12 => {
                            m.sort_unstable();
                            m.dedup();
                            n.merania = m;
                            true
                        }
                        _ => false,
                    }
                }
                "internet_zmluva_mbs" => {
                    v.is_empty() || mbs(v).map(|x| n.internet_zmluva_mbs = Some(x)).is_some()
                }
                "rezerva_domacnost" => {
                    v.is_empty() || mbs(v).map(|x| n.rezerva_domacnost_mbs = Some(x)).is_some()
                }
                "meranie_najviac_mb" => v
                    .parse::<u32>()
                    .ok()
                    .filter(|x| (50..=5000).contains(x))
                    .map(|x| n.meranie_najviac_mb = x)
                    .is_some(),
                "prikaz" => match prikaz(v) {
                    Ok(p) => {
                        n.prikazy.push(p);
                        true
                    }
                    Err(e) => {
                        n.chyby.push(format!("riadok {c}: prikaz – {e}"));
                        continue;
                    }
                },
                // H334: chybný riadok sa celý preskočí – Hýfa na diaľku ostane vypnutá (bezpečná strana)
                "hyfa_krabicky" => match hyfa_krabicky(v) {
                    Some(z) => {
                        n.hyfa_krabicky = Some(z);
                        true
                    }
                    None => {
                        n.hyfa_krabicky = Some(Vec::new());
                        false
                    }
                },
                _ => {
                    n.chyby.push(format!(
                        "riadok {c}: neznámy kľúč „{}“",
                        k.chars().take(40).collect::<String>()
                    ));
                    continue;
                }
            };
            if !ok {
                n.chyby.push(format!("riadok {c}: chybná hodnota {k}"));
            }
        }
        n
    }

    /// Platí príkaz v miestnom čase (`dnes`, `minuta`)? `udalost_nastala` – nastala udalosť `plati_kym` (zberač).
    pub fn plati(p: &Prikaz, dnes: Datum, minuta: u32, udalost_nastala: bool) -> bool {
        if let Some((d, m)) = p.plati_do
            && (dnes, minuta) >= (d, m)
        {
            return false;
        }
        // H334: príkaz zapísaný vopred ešte neplatí
        if let Some((d, m)) = p.plati_od
            && (dnes, minuta) < (d, m)
        {
            return false;
        }
        !(p.plati_kym.is_some() && udalost_nastala)
    }

    /// **H334:** režim Hýfy na diaľku pre krabičku s číslom `cislo` (zo zoznamu zariadení zberača). `None` = riadok
    /// `hyfa_krabicky=` chýba (len karta); krabička bez čísla alebo mimo zoznamu = vypnutá na diaľku.
    pub fn rezim_krabicky(&self, cislo: Option<u32>) -> Option<RezimHyfy> {
        let z = self.hyfa_krabicky.as_ref()?;
        Some(
            cislo
                .and_then(|c| z.iter().find(|(x, _)| *x == c).map(|(_, r)| *r))
                .unwrap_or(RezimHyfy::Vypnuta),
        )
    }

    /// **H334:** popis `hyfa_krabicky` pre denník zberača (`-` = riadok chýba, `nikto` = prázdny zoznam).
    pub fn popis_krabiciek(&self) -> String {
        match &self.hyfa_krabicky {
            None => "-".into(),
            Some(z) if z.is_empty() => "nikto".into(),
            Some(z) => z
                .iter()
                .map(|(c, r)| match r {
                    RezimHyfy::Plna => format!("{c:02}"),
                    r => format!("{c:02}:{}", r.meno()),
                })
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    /// Účinné hodnoty v danej chvíli (príkazy majú prednosť; neskorší príkaz pred skorším).
    pub fn ucinne(&self, dnes: Datum, minuta: u32, udalost: &dyn Fn(&Prikaz) -> bool) -> Ucinne {
        let mut u = Ucinne {
            prednost: self.internet_prednost,
            filmy_v_okne: self.filmy_naraz_najviac,
            filmy_vzdy: None,
            bez_4k: self.bez_4k_v_case_prednosti,
            rezerva_mbs: self.rezerva_domacnost_mbs,
            prikazy: Vec::new(),
        };
        for p in self.prikazy.iter().filter(|p| Nastavenie::plati(p, dnes, minuta, udalost(p))) {
            match p.zmena {
                Zmena::FilmyNarazNajviac(n) => u.filmy_vzdy = Some(u.filmy_vzdy.map_or(n, |x| x.min(n))),
                Zmena::RezervaDomacnost(r) => u.rezerva_mbs = Some(r),
                Zmena::Bez4k(b) => u.bez_4k = b,
                Zmena::InternetPrednost(o) => u.prednost = o,
            }
            u.prikazy.push(p.text.clone());
        }
        u
    }
}

/// Účinné nastavenie v jednej chvíli.
#[derive(Debug, Clone, PartialEq)]
pub struct Ucinne {
    pub prednost: (u32, u32),
    pub filmy_v_okne: u32,
    /// príkaz: najviac toľko filmov celý deň
    pub filmy_vzdy: Option<u32>,
    pub bez_4k: bool,
    pub rezerva_mbs: Option<f64>,
    /// texty platných príkazov
    pub prikazy: Vec<String>,
}

/// Minúta dňa je v okne od–do (aj cez polnoc).
pub fn v_okne(minuta_dna: u32, (od, do_): (u32, u32)) -> bool {
    let do_ = do_ % 1440;
    if od <= do_ { (od..do_).contains(&minuta_dna) } else { minuta_dna >= od || minuta_dna < do_ }
}

// ---------------------------------------------------------------------------------------------------------------
// Kalendár
// ---------------------------------------------------------------------------------------------------------------

/// Veľkonočná nedeľa (gregoriánsky kalendár) – „anonymný gregoriánsky algoritmus“ (Meeus, Astronomical
/// Algorithms, kap. 8; pôvodne Nature 1876).
pub fn velkonocna_nedela(r: i32) -> (u32, u32) {
    let a = r % 19;
    let b = r / 100;
    let c = r % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mesiac = (h + l - 7 * m + 114) / 31;
    let den = (h + l - 7 * m + 114) % 31 + 1;
    (mesiac as u32, den as u32)
}

/// Deň pracovného pokoja SR (zákon č. 241/1993 Z. z., znenie od 29. 10. 2026: § 1, § 2 ods. 2, § 4b – v roku
/// 2026 nie sú 8. 5. a 15. 9.). Vianoce (24.–26. 12.) tu sú tiež.
pub fn den_pokoja_sr((r, m, d): Datum) -> bool {
    let z = crate::cas::dni_z_datumu(r, m, d);
    let (vm, vd) = velkonocna_nedela(r);
    let nedela = crate::cas::dni_z_datumu(r, vm, vd);
    if z == nedela - 2 || z == nedela + 1 {
        return true;
    }
    match (m, d) {
        (1, 1) | (1, 6) | (5, 1) | (7, 5) | (8, 29) | (11, 1) | (12, 24) | (12, 25) | (12, 26) => true,
        (5, 8) | (9, 15) => r != 2026,
        _ => false,
    }
}

/// Deň v týždni: 0 = pondelok … 6 = nedeľa.
pub fn den_tyzdna((r, m, d): Datum) -> u32 {
    // 1. 1. 1970 bol štvrtok (3)
    ((crate::cas::dni_z_datumu(r, m, d) + 3).rem_euclid(7)) as u32
}

/// Druh dňa: sobota, nedeľa a dni pracovného pokoja SR mimo Vianoc (24.–26. 12. patria obdobiu `sviatky`) = víkend.
pub fn druh_dna(d: Datum) -> DruhDna {
    let vianoce = d.1 == 12 && (24..=26).contains(&d.2);
    if den_tyzdna(d) >= 5 || (den_pokoja_sr(d) && !vianoce) { DruhDna::Vikend } else { DruhDna::Pracovny }
}

/// Obdobie dňa: výslovné z `HYFA.TXT`, inak automaticky `sviatky` od 23. 12. do dňa pred `navrat_do_prace`
/// (bez neho do 6. 1. vrátane).
pub fn obdobie(d: Datum, n: &Nastavenie) -> Obdobie {
    if let Some(o) = n.obdobie {
        return o;
    }
    let z = crate::cas::dni_z_datumu(d.0, d.1, d.2);
    // začiatok sviatkov: 23. 12. tohto roka, alebo minulého (január)
    let rok_zaciatku = if d.1 == 12 && d.2 >= 23 { d.0 } else { d.0 - 1 };
    let zaciatok = crate::cas::dni_z_datumu(rok_zaciatku, 12, 23);
    let koniec = match n.navrat_do_prace {
        Some((r, m, dd)) if crate::cas::dni_z_datumu(r, m, dd) > zaciatok => {
            crate::cas::dni_z_datumu(r, m, dd)
        }
        _ => crate::cas::dni_z_datumu(rok_zaciatku + 1, 1, 7),
    };
    if z >= zaciatok && z < koniec { Obdobie::Sviatky } else { Obdobie::Bezne }
}

// ---------------------------------------------------------------------------------------------------------------
// Pokyn zberača krabičke
// ---------------------------------------------------------------------------------------------------------------

/// Pokyn zberača pre Hýfu jednej krabičky (odpoveď na [`ZIADOST`] – text `kľúč=hodnota`).
#[derive(Debug, Clone, PartialEq)]
pub struct Pokyn {
    /// `HYFA.TXT` alebo `predvolene`
    pub zdroj: String,
    pub prednost: (u32, u32),
    pub bez_4k: bool,
    pub merania: Vec<u32>,
    /// táto krabička smie teraz hrať film (koordinácia – kapacita, príkaz, okno)
    pub smie_film: bool,
    /// táto krabička bude smieť hrať aj v okne prednosti (prvá v poradí)
    pub vecer_smie_film: bool,
    /// koľko krabičiek smie teraz hrať naraz (`None` = bez obmedzenia)
    pub filmy_naraz: Option<u32>,
    /// `4k`, `1080p`, `720p` alebo `-` (nevieme)
    pub kvalita_najviac: String,
    pub obdobie: Obdobie,
    pub chyby: usize,
    /// popis výpočtu (len čísla – do denníka krabičky)
    pub vypocet: String,
    /// **H334:** režim Hýfy na diaľku pre túto krabičku (`hyfa_krabicky=` v HYFA.TXT); `None` = riadok chýba
    /// alebo starší zberač – platí len karta
    pub hyfa_rezim: Option<RezimHyfy>,
}

impl Default for Pokyn {
    fn default() -> Pokyn {
        Pokyn {
            zdroj: "predvolene".into(),
            prednost: PREDVOLENA_PREDNOST,
            bez_4k: true,
            merania: PREDVOLENE_MERANIA.to_vec(),
            smie_film: true,
            vecer_smie_film: false,
            filmy_naraz: None,
            kvalita_najviac: "-".into(),
            obdobie: Obdobie::Bezne,
            chyby: 0,
            vypocet: String::new(),
            hyfa_rezim: None,
        }
    }
}

impl Pokyn {
    pub fn do_textu(&self) -> String {
        let an = |b: bool| if b { "ano" } else { "nie" };
        format!(
            "# ORCHIDEA – pokyn zberača pre Hýfu (H306)\nzdroj={}\ninternet_prednost={}-{}\nbez_4k_v_case_prednosti={}\n\
             merania={}\nmeranie_pauza={}-{}\nsmie_film={}\nvecer_smie_film={}\nfilmy_naraz={}\nkvalita_najviac={}\n\
             obdobie={}\nchyby={}\nvypocet={}\nhyfa_rezim={}\n",
            self.zdroj,
            do_hhmm(self.prednost.0),
            do_hhmm(self.prednost.1),
            an(self.bez_4k),
            self.merania.iter().map(|m| do_hhmm(*m)).collect::<Vec<_>>().join(","),
            PAUZA_PRED_MIN,
            PAUZA_PO_MIN,
            an(self.smie_film),
            an(self.vecer_smie_film),
            self.filmy_naraz.map_or("-".into(), |n| n.to_string()),
            self.kvalita_najviac,
            self.obdobie.meno(),
            self.chyby,
            self.vypocet,
            self.hyfa_rezim.map_or("-", RezimHyfy::meno)
        )
    }

    /// Rozbor pokynu (neznáme riadky sa preskočia – novší zberač môže pridať ďalšie).
    pub fn z_textu(t: &str) -> Option<Pokyn> {
        if !t.starts_with("# ORCHIDEA – pokyn zberača pre Hýfu") {
            return None;
        }
        let mut p = Pokyn::default();
        for r in t.lines() {
            let Some((k, v)) = r.split_once('=') else { continue };
            match k {
                "zdroj" => p.zdroj = v.chars().take(40).collect(),
                "internet_prednost" => p.prednost = okno(v)?,
                "bez_4k_v_case_prednosti" => p.bez_4k = ano_nie(v)?,
                "merania" => {
                    p.merania = v.split(',').filter(|x| !x.is_empty()).filter_map(hhmm).take(12).collect()
                }
                "smie_film" => p.smie_film = ano_nie(v)?,
                "vecer_smie_film" => p.vecer_smie_film = ano_nie(v)?,
                "filmy_naraz" => p.filmy_naraz = v.parse().ok(),
                "kvalita_najviac" => p.kvalita_najviac = v.chars().take(8).collect(),
                "obdobie" => p.obdobie = Obdobie::z_mena(v).unwrap_or(Obdobie::Bezne),
                "chyby" => p.chyby = v.parse().unwrap_or(0),
                "vypocet" => p.vypocet = v.chars().take(300).collect(),
                // H334: `-` alebo neznáme slovo = bez režimu na diaľku (len karta)
                "hyfa_rezim" => p.hyfa_rezim = RezimHyfy::z_mena(v),
                _ => {}
            }
        }
        Some(p)
    }

    /// Okná meraní internetu (od–do v minútach dňa), keď krabičky nesťahujú.
    pub fn okna_merani(&self) -> Vec<(u32, u32)> {
        self.merania.iter().map(|m| ((m + 1440 - PAUZA_PRED_MIN) % 1440, (m + PAUZA_PO_MIN) % 1440)).collect()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozbor_hyfa_txt_prikazy_a_chyby() {
        let t = "\u{feff}# poznámka\r\ninternet_prednost=17:00-23:00\r\nfilmy_naraz_najviac=1\r\n\
                 bez_4k_v_case_prednosti=ano\r\nobdobie=sviatky\r\nmerania=01:30,03:30,05:00,10:30,15:30,21:30\r\n\
                 internet_zmluva_mbs=\r\nprikaz=filmy_naraz_najviac=1; plati_do=2026-12-20 23:00\r\n\
                 prikaz=rezerva_domacnost=60Mb/s; plati_kym=nocne_meranie_hotove\r\nzle\r\nnieco=1\r\n\
                 filmy_naraz_najviac=xx\r\nprikaz=lietaj=1\r\n";
        let n = Nastavenie::z_textu(t);
        assert_eq!(n.internet_prednost, (1020, 1380));
        assert_eq!(n.filmy_naraz_najviac, 1);
        assert_eq!(n.obdobie, Some(Obdobie::Sviatky));
        assert_eq!(n.merania, PREDVOLENE_MERANIA.to_vec());
        assert_eq!(n.internet_zmluva_mbs, None);
        assert_eq!(n.prikazy.len(), 2);
        assert_eq!(n.prikazy[0].zmena, Zmena::FilmyNarazNajviac(1));
        assert_eq!(n.prikazy[0].plati_do, Some(((2026, 12, 20), 1380)));
        assert_eq!(n.prikazy[1].zmena, Zmena::RezervaDomacnost(60.0));
        assert_eq!(n.prikazy[1].plati_kym.as_deref(), Some(UDALOST_NOCNE_MERANIE));
        assert_eq!(n.chyby.len(), 4, "{:?}", n.chyby);
        // príkazy: do 20. 12. 23:00 celý deň najviac 1 film; rezerva, kým nie je nočné meranie
        let u = n.ucinne((2026, 12, 19), 600, &|_| false);
        assert_eq!((u.filmy_vzdy, u.rezerva_mbs, u.prikazy.len()), (Some(1), Some(60.0), 2));
        let u = n.ucinne((2026, 12, 20), 1380, &|_| true);
        assert_eq!((u.filmy_vzdy, u.rezerva_mbs, u.prikazy.len()), (None, None, 0));
        // prázdny súbor = predvolené
        assert_eq!(Nastavenie::z_textu(""), Nastavenie::default());
        let z =
            Nastavenie::z_textu("internet_zmluva_mbs=500\nmerania=21:30,01:30\nnavrat_do_prace=2027-01-08\n");
        assert_eq!(
            (z.internet_zmluva_mbs, z.merania, z.navrat_do_prace),
            (Some(500.0), vec![90, 1290], Some((2027, 1, 8)))
        );
    }

    /// **H334:** `plati_od` (príkaz vopred na pondelok a utorok), `hyfa_krabicky` (Hýfa na diaľku podľa čísla),
    /// chybné riadky na bezpečnej strane.
    #[test]
    fn h334_plati_od_a_hyfa_krabicky() {
        let t = "prikaz=rezerva_domacnost=30Mb/s; plati_od=2026-12-21 08:00; plati_do=2026-12-21 15:30\n\
                 prikaz=filmy_naraz_najviac=5; plati_od=2026-12-22 08:00; plati_do=2026-12-22 15:30\n\
                 prikaz=bez_4k_v_case_prednosti=nie; plati_od=2026-12-23\n\
                 prikaz=rezerva_domacnost=10; plati_od=2026-12-22 10:00; plati_do=2026-12-22 09:00\n\
                 prikaz=rezerva_domacnost=10; plati_od=2026-13-01\n\
                 hyfa_krabicky=02,03:sledovanie, 04:sledovanie ,05,6\n";
        let n = Nastavenie::z_textu(t);
        assert_eq!(n.prikazy.len(), 3, "{:?}", n.chyby);
        assert_eq!(n.chyby.len(), 2, "{:?}", n.chyby);
        // H488: robot na meranie na diaľku
        use RezimHyfy as R;
        assert_eq!(hyfa_krabicky("05:robot-skuska,03:robot"), Some(vec![(5, R::RobotSkuska), (3, R::Robot)]));
        assert!([R::Robot, R::RobotSkuska].iter().all(|r| R::z_mena(r.meno()) == Some(*r)));
        assert!(n.chyby[0].contains("plati_od nie je pred plati_do"), "{:?}", n.chyby);
        assert!(n.chyby[1].contains("chybný dátum plati_od"), "{:?}", n.chyby);
        assert_eq!(n.prikazy[0].plati_od, Some(((2026, 12, 21), 480)));
        assert_eq!(n.prikazy[2].plati_od, Some(((2026, 12, 23), 0)), "len dátum = od polnoci");
        // pred začiatkom nič, počas pondelka rezerva 30, po 15:30 nič; utorok najviac 5 filmov
        let u = n.ucinne((2026, 12, 21), 479, &|_| false);
        assert_eq!((u.rezerva_mbs, u.filmy_vzdy, u.prikazy.len()), (None, None, 0));
        let u = n.ucinne((2026, 12, 21), 480, &|_| false);
        assert_eq!((u.rezerva_mbs, u.filmy_vzdy, u.prikazy.len()), (Some(30.0), None, 1));
        let u = n.ucinne((2026, 12, 21), 930, &|_| false);
        assert_eq!(u.prikazy.len(), 0);
        let u = n.ucinne((2026, 12, 22), 600, &|_| false);
        assert_eq!((u.rezerva_mbs, u.filmy_vzdy), (None, Some(5)));
        let u = n.ucinne((2026, 12, 23), 0, &|_| false);
        assert!(!u.bez_4k);
        // Hýfa na diaľku podľa čísla krabičky
        assert_eq!(n.popis_krabiciek(), "02,03:sledovanie,04:sledovanie,05,06");
        assert_eq!(n.rezim_krabicky(Some(2)), Some(RezimHyfy::Plna));
        assert_eq!(n.rezim_krabicky(Some(4)), Some(RezimHyfy::Sledovanie));
        assert_eq!(n.rezim_krabicky(Some(6)), Some(RezimHyfy::Plna));
        assert_eq!(n.rezim_krabicky(Some(1)), Some(RezimHyfy::Vypnuta), "01 zatiaľ nie");
        assert_eq!(n.rezim_krabicky(None), Some(RezimHyfy::Vypnuta), "krabička bez čísla");
        // riadok chýba = len karta; prázdny = nikto; chybný = nikto a chyba do denníka
        let bez = Nastavenie::default();
        assert_eq!((bez.rezim_krabicky(Some(2)), bez.popis_krabiciek()), (None, "-".into()));
        let prazdny = Nastavenie::z_textu("hyfa_krabicky=\n");
        assert_eq!((prazdny.rezim_krabicky(Some(2)), prazdny.chyby.len()), (Some(RezimHyfy::Vypnuta), 0));
        assert_eq!(prazdny.popis_krabiciek(), "nikto");
        for zle in ["02,x", "02:lietaj", "02,02", "02:vypnuta", "1234", "0", "02;03"] {
            let z = Nastavenie::z_textu(&format!("hyfa_krabicky={zle}\n"));
            assert_eq!(z.rezim_krabicky(Some(2)), Some(RezimHyfy::Vypnuta), "{zle}");
            assert_eq!(z.chyby.len(), 1, "{zle}");
        }
        for r in [RezimHyfy::Vypnuta, RezimHyfy::Sledovanie, RezimHyfy::Plna] {
            assert_eq!(RezimHyfy::z_mena(r.meno()), Some(r));
        }
    }

    #[test]
    fn kalendar_sr_obdobie_a_cast_dna() {
        assert_eq!(velkonocna_nedela(2026), (4, 5));
        assert_eq!(velkonocna_nedela(2027), (3, 28));
        assert_eq!(velkonocna_nedela(2025), (4, 20));
        assert!(
            den_pokoja_sr((2026, 4, 3)) && den_pokoja_sr((2026, 4, 6)),
            "Veľký piatok, Veľkonočný pondelok"
        );
        assert!(!den_pokoja_sr((2026, 5, 8)) && den_pokoja_sr((2027, 5, 8)), "§ 4b – 2026");
        assert!(!den_pokoja_sr((2026, 9, 1)) && !den_pokoja_sr((2026, 11, 17)), "§ 2 ods. 3");
        assert_eq!(den_tyzdna((2026, 12, 18)), 4, "piatok");
        assert_eq!(druh_dna((2026, 12, 18)), DruhDna::Pracovny);
        assert_eq!(druh_dna((2026, 12, 19)), DruhDna::Vikend);
        assert_eq!(druh_dna((2027, 1, 6)), DruhDna::Vikend, "Traja králi (streda)");
        assert_eq!(druh_dna((2026, 12, 24)), DruhDna::Pracovny, "Vianoce = obdobie sviatky, nie víkend");
        let n = Nastavenie::default();
        assert_eq!(obdobie((2026, 12, 22), &n), Obdobie::Bezne);
        assert_eq!(obdobie((2026, 12, 23), &n), Obdobie::Sviatky);
        assert_eq!(obdobie((2027, 1, 6), &n), Obdobie::Sviatky);
        assert_eq!(obdobie((2027, 1, 7), &n), Obdobie::Bezne);
        let n = Nastavenie { navrat_do_prace: Some((2027, 1, 11)), ..Nastavenie::default() };
        assert_eq!(obdobie((2027, 1, 8), &n), Obdobie::Sviatky);
        assert_eq!(obdobie((2027, 1, 11), &n), Obdobie::Bezne);
        let n = Nastavenie { obdobie: Some(Obdobie::Sviatky), ..Nastavenie::default() };
        assert_eq!(obdobie((2026, 12, 1), &n), Obdobie::Sviatky);
        assert_eq!(cast_dna(90), CastDna::Noc);
        assert_eq!(cast_dna(630), CastDna::Den);
        assert_eq!(cast_dna(1290), CastDna::Vecer);
        assert_eq!(cast_dna(1385), CastDna::Noc);
    }

    #[test]
    fn subor_a_pokyn() {
        let s = Subor { text: Some("filmy_naraz_najviac=1\n".into()) };
        assert_eq!(Subor::z_bajtov(&s.do_bajtov()).unwrap(), s);
        assert_eq!(Subor::z_bajtov(&Subor::default().do_bajtov()).unwrap(), Subor::default());
        assert!(Subor::z_bajtov(b"OTZ1\x01a").is_err());
        assert_ne!(s.odtlacok(), Subor::default().odtlacok());
        let p = Pokyn {
            zdroj: "HYFA.TXT".into(),
            smie_film: false,
            vecer_smie_film: true,
            filmy_naraz: Some(1),
            kvalita_najviac: "1080p".into(),
            obdobie: Obdobie::Sviatky,
            vypocet: "kapacita_mbs=280 rezerva_mbs=112".into(),
            ..Pokyn::default()
        };
        assert_eq!(Pokyn::z_textu(&p.do_textu()), Some(p.clone()));
        assert!(p.do_textu().contains("\nhyfa_rezim=-\n"));
        // H334: režim na diaľku tam a späť; starý pokyn bez riadku = bez režimu
        for r in [RezimHyfy::Vypnuta, RezimHyfy::Sledovanie, RezimHyfy::Plna] {
            let q = Pokyn { hyfa_rezim: Some(r), ..p.clone() };
            assert_eq!(Pokyn::z_textu(&q.do_textu()), Some(q));
        }
        let stary = p.do_textu().replace("hyfa_rezim=-\n", "");
        assert_eq!(Pokyn::z_textu(&stary).unwrap().hyfa_rezim, None);
        assert_eq!(Pokyn::z_textu("nieco"), None);
        assert_eq!(p.okna_merani()[0], (89, 93));
        assert!(v_okne(1439, (1380, 60)) && !v_okne(60, (1380, 60)));
    }
}
