//! **Sťahovanie s pokračovaním** (H467) – vykonávač [`PlanStiahnutia`] nad abstraktnou sieťou
//! ([`SietStiahnutia`]): krabička aj Windows dodajú vlastné HTTP (`orchidea-siet`), skúšky falošný server.
//!
//! **Šetrnosť k serveru** – účet IPTV dovolí len jedno spojenie naraz:
//! - vždy len **jedno spojenie**: telo odpovede si požičiava sieť (`OdpovedSiete<'_>`), takže ďalšiu požiadavku
//!   prekladač nedovolí, kým sa predošlé telo nezavrie,
//! - 429 a 503 → čakanie podľa `Retry-After` (RFC 9110 §10.2.3), inak 30 s a ďalej dvojnásobok až do 10 min;
//!   najviac N pokusov bez pokroku; po prerušení, ktoré niečo prinieslo, krátka pauza (spojenie sa uvoľní),
//! - kandidáti archívu sa skúšajú po poradí s pauzou medzi nimi; ďalší len vtedy, keď predošlý nedal nič.
//!
//! **Pokračovanie – rozhodnutie:** surový prúd sa ukladá do dočasného `<meno>.ts.cast` (súbory MKV/MP4 bez zmeny
//! do `<meno>.mp4.cast`) a prebalí sa na MKV **až na konci**. Dôvod: MKV sa nedá jednoducho a správne predĺžiť –
//! Cues, SeekHead, Duration a dĺžka segmentu sa zapisujú na konci a stav prebaľovača (poradie paketov, čakajúce
//! rámce, rozbalenie PTS) sa medzi behmi neuloží. Surový TS sa len pripája na koniec, takže pokračovanie je
//! presné na bajt (Range `bytes=N-`) a pri HLS na hranicu segmentu (neúplný segment sa odreže). Cena: na chvíľu
//! dvojnásobné miesto na disku (TS + MKV) a prebalenie trvá po stiahnutí (rýchle, len prekladanie bajtov).
//!
//! **Stav** ([`crate::stav`]) je v `<meno>.mkv.stav` bez adresy (kontrolný súčet hlavičky plánu). Priamy súbor:
//! 206 → pokračuje, 200 → server Range nevie, začne sa odznova, 416 → už je všetko. HLS: VOD (`EXT-X-ENDLIST`)
//! postupne s pamäťou posledného segmentu, archív bez `ENDLIST` obnovuje zoznam najviac raz za cieľovú dĺžku
//! segmentu. Po úspechu sa dočasné súbory zmažú.
//!
//! **HLS s vydaniami** (H479, [`vydania`]): archív a VOD v tvare HLS s fMP4 a samostatnými zvukovými vydaniami
//! a titulkami – každá stopa sa sťahuje do vlastného dočasného súboru (striedavo po segmentoch, stále jedno
//! spojenie) a na konci sa všetko zlúči do jedného MKV ([`crate::zlucenie`]). Priamy kandidát (`.ts`,
//! `timeshift.php`), ktorý presmeruje na zoznam HLS, pokračuje rovno ako HLS (bez skúšania ďalších kandidátov).
//!
//! **Súkromie:** adresy sú len [`TajnaAdresa`]; do udalostí, chýb, stavu ani riadku čiernej skrinky nejde nič
//! z adresy (ani adresa segmentu – môže niesť token).

use crate::http::{self, RozsahObsahu};
use crate::kapitoly;
use crate::plan::{DruhStiahnutia, Forma, Kandidat, Orezanie, PlanStiahnutia, Spracovanie};
use crate::prebalenie::{Prebalovac, StavStopy, Suhrn, VolbyPrebalenia, ZaznamStopy};
use crate::sonda::{StopaZdroja, sonda_stop};
use crate::stav::StavPokracovania;
use lyra_iptv::TajnaAdresa;
use orchidea_media::DruhStopy;
use orchidea_media::hls::{self, Hls, MedialnyZoznam, Segment};
use orchidea_media::odkaz;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod vydania;
pub use vydania::{NAJVIAC_POSUN_PDT_S, cas_programu_ms, oprava_pdt};

/// Veľkosť kúska čítania a prebaľovania.
pub const KUS: usize = 64 << 10;
/// Najviac presmerovaní jednej požiadavky.
const NAJVIAC_PRESMEROVANI: usize = 5;
/// Krok čakania – medzi krokmi sa overuje zrušenie.
const KROK_CAKANIA_MS: u64 = 250;
/// Najdlhšie čakanie podľa `Retry-After` (väčšie hodnoty sa skrátia).
const NAJDLHSI_RETRY_AFTER_MS: u64 = 3_600_000;
/// Udalosť pokroku najviac raz za toľko ms.
const POKROK_KAZDYCH_MS: u128 = 500;
/// O koľko smie sťahovanie zaostať za šetrným tempom, kým sa meranie začne odznova.
const ZDRZANIE_TEMPA_MS: u64 = 30_000;
/// Najmenší podiel zapísaných údajov, pri ktorom výsledok ešte zodpovedá stiahnutým ([`Kontext::zodpoveda`]).
const NAJMENEJ_ZAPISANE: f64 = 0.5;
/// Z koľkých prijatých bajtov sa zistia stopy pre obrazovku (prvý a druhý pokus).
const STOPY_Z_BAJTOV: [u64; 2] = [3 << 20, 8 << 20];
/// Koľko bajtov začiatku surového súboru sa prezrie pri hľadaní prvého PTS.
const HLADANIE_PTS: usize = 4 << 20;

// ------------------------------------------------------------------------------------------------ sieť

/// Požadovaný úsek (hlavička `Range`, RFC 9110 §14.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rozsah {
    pub od: u64,
    /// posledný bajt vrátane; `None` = do konca
    pub po: Option<u64>,
}

impl Rozsah {
    /// Hodnota hlavičky: `bytes=od-` alebo `bytes=od-po`.
    pub fn hlavicka(&self) -> String {
        match self.po {
            Some(po) => format!("bytes={}-{po}", self.od),
            None => format!("bytes={}-", self.od),
        }
    }
}

/// Hlavičky odpovede, ktoré sťahovanie potrebuje.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HlavickyOdpovede {
    pub stav: u16,
    /// `Content-Length` (dĺžka tela tejto odpovede)
    pub dlzka: Option<u64>,
    /// `Content-Range`
    pub rozsah: Option<String>,
    /// `Retry-After`
    pub opakovat_po: Option<String>,
    /// `Content-Type`
    pub typ: Option<String>,
    /// `Location` (absolútna alebo relatívna)
    pub presmerovanie: Option<String>,
}

/// Odpoveď siete: hlavičky a telo. Telo si požičiava sieť – kým žije, ďalšia požiadavka nie je možná.
pub struct OdpovedSiete<'a> {
    pub hlavicky: HlavickyOdpovede,
    pub telo: Box<dyn Read + 'a>,
}

impl std::fmt::Debug for OdpovedSiete<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OdpovedSiete").field("hlavicky", &self.hlavicky).finish_non_exhaustive()
    }
}

/// Sieť sťahovania – dodá hostiteľ (krabička, Windows) alebo skúška.
pub trait SietStiahnutia {
    /// GET adresy; s `rozsah` aj hlavička `Range`. Presmerovanie **nenasledovať** (vrátiť 3xx s `Location`) –
    /// rieši ho vykonávač. Zavretie (drop) tela zavrie spojenie. Chyba = krátke slovo, **nikdy adresa**.
    fn ziskaj(&mut self, adresa: &TajnaAdresa, rozsah: Option<Rozsah>) -> Result<OdpovedSiete<'_>, String>;

    /// Čakanie (skúšky môžu len posunúť vlastné hodiny).
    fn cakaj(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    /// Hodiny v ms (na rozostupy obnovy zoznamu HLS).
    fn teraz_ms(&mut self) -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
    }

    /// Čas v sekundách od 1970 (UTC) – dátum v `Retry-After`.
    fn teraz_unix_s(&mut self) -> i64 {
        (self.teraz_ms() / 1000) as i64
    }
}

// ---------------------------------------------------------------------------------------- udalosti

/// Druh chyby (slovo do riadku čiernej skrinky).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhChyby {
    /// sieť zlyhávala aj po pokusoch
    Siet,
    /// server odpovedal chybou alebo nezmyslom uprostred sťahovania
    Server,
    /// žiadny kandidát nedal obsah (404, 403, nie je to TS …)
    Nedostupne,
    /// obsah sa nedá spracovať (šifrované HLS, zmena `EXT-X-MAP` …)
    Obsah,
    /// zápis na disk
    Disk,
    /// prebalenie na MKV
    Prebalenie,
    /// výstupný súbor už existuje (a nie je čo dokončiť)
    Existuje,
    /// zrušené človekom
    Zrusene,
    /// archív začína v inom čase, než sa žiadalo (`posun_pdt` v zhrnutí) – nič sa nestiahlo, treba opraviť posun
    /// času servera ([`VolbyStahovania::over_cas_servera`])
    CasServera,
}

impl DruhChyby {
    pub fn slovo(self) -> &'static str {
        match self {
            DruhChyby::Siet => "siet",
            DruhChyby::Server => "server",
            DruhChyby::Nedostupne => "nedostupne",
            DruhChyby::Obsah => "obsah",
            DruhChyby::Disk => "disk",
            DruhChyby::Prebalenie => "prebalenie",
            DruhChyby::Existuje => "existuje",
            DruhChyby::Zrusene => "zrusene",
            DruhChyby::CasServera => "cas_servera",
        }
    }
}

/// Udalosť pre hostiteľa (obrazovka, čierna skrinka).
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    /// `segment` = hotových segmentov HLS (priamy súbor 0), `segmentov` = koľko ich je (VOD), rýchlosť v bitoch
    /// za sekundu od začiatku tohto behu.
    Pokrok {
        bajtov: u64,
        celkom: Option<u64>,
        segment: u64,
        segmentov: Option<u64>,
        rychlost_bps: u64,
    },
    /// Stopy, ktoré sa práve sťahujú – raz za beh, z už prijatých údajov (bez ďalšej požiadavky na server).
    Stopy(Vec<StopaZdroja>),
    Hotovo {
        subor: PathBuf,
        trvanie_ms: i64,
        stopy: Vec<ZaznamStopy>,
    },
    Chyba {
        druh: DruhChyby,
        dovod_bez_adresy: String,
    },
}

/// Súhrn behu pre riadok čiernej skrinky (len štruktúra, žiadne mená ani adresy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zhrnutie {
    pub druh: DruhStiahnutia,
    pub forma: Forma,
    /// `hotovo` alebo slovo [`DruhChyby`]
    pub stav: &'static str,
    pub bajtov: u64,
    pub ms: u64,
    pub stop_zvuku: usize,
    pub stop_titulkov: usize,
    /// stopy prúdu, ktoré sa do MKV nezapísali
    pub preskocenych: usize,
    /// H479: posun orezania podľa `EXT-X-PROGRAM-DATE-TIME` (s) a či sa použil
    pub posun_pdt: Option<(i64, bool)>,
    /// výsledný súbor: MB a dĺžka záznamu v sekundách (0 = žiadny)
    pub vystup_mb: u32,
    pub trvanie_s: u32,
}

impl Zhrnutie {
    /// `STIAHNUTIE druh=… forma=… stav=… bajtov= ms= stop_zvuku= stop_titulkov= preskocenych=`
    pub fn riadok(&self) -> String {
        let pdt = match self.posun_pdt {
            Some((s, p)) => format!(" posun_pdt_s={s} pouzity={}", u8::from(p)),
            None => String::new(),
        };
        let vysledok = match self.trvanie_s {
            0 => String::new(),
            s => format!(" vystup_mb={} trvanie_s={s}", self.vystup_mb),
        };
        format!(
            "STIAHNUTIE druh={} forma={} stav={} bajtov={} ms={} stop_zvuku={} stop_titulkov={} preskocenych={}{vysledok}{pdt}",
            self.druh.slovo(),
            self.forma.slovo(),
            self.stav,
            self.bajtov,
            self.ms,
            self.stop_zvuku,
            self.stop_titulkov,
            self.preskocenych
        )
    }
}

/// Úspešné sťahovanie.
#[derive(Debug, Clone)]
pub struct Hotove {
    pub subor: PathBuf,
    pub trvanie_ms: i64,
    pub stopy: Vec<ZaznamStopy>,
    pub zhrnutie: Zhrnutie,
}

/// Neúspešné alebo zrušené sťahovanie; dočasné súbory a stav ostávajú (dá sa pokračovať).
#[derive(Debug, Clone)]
pub struct ChybaStiahnutia {
    pub druh: DruhChyby,
    pub dovod: String,
    pub zhrnutie: Zhrnutie,
}

impl std::fmt::Display for ChybaStiahnutia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "sťahovanie: {} ({})", self.dovod, self.druh.slovo())
    }
}

impl std::error::Error for ChybaStiahnutia {}

/// Háčik opravy orezania podľa prvého PTS stiahnutého prúdu (tiky 90 kHz) – keď server vráti iný začiatok, ako
/// sa žiadal. Bez háčika platí orezanie z plánu.
pub type OpravaOrezania = fn(&PlanStiahnutia, Orezanie, Option<i64>) -> Orezanie;

/// Voľby sťahovania.
#[derive(Debug, Clone)]
pub struct VolbyStahovania {
    /// najviac pokusov bez pokroku
    pub najviac_pokusov: u32,
    /// prvé čakanie bez `Retry-After`; ďalej dvojnásobok
    pub prva_pauza_ms: u64,
    pub najdlhsia_pauza_ms: u64,
    /// pauza po prerušení, ktoré niečo prinieslo (server uvoľní jediné spojenie účtu)
    pub pauza_po_preruseni_ms: u64,
    pub pauza_medzi_kandidatmi_ms: u64,
    /// stav sa uloží aspoň po toľkých bajtoch (a vždy po segmente, prerušení a na konci)
    pub stav_kazdych_bajtov: u64,
    /// najväčší zoznam HLS
    pub najviac_zoznamu: usize,
    /// zoznam bez `ENDLIST`, ktorý sa toľkokrát za sebou nezmenil, sa berie ako hotový
    pub najviac_nezmenenych: u32,
    pub prebalenie: VolbyPrebalenia,
    /// použiť orezanie z plánu (archív)
    pub orezat: bool,
    pub oprava_orezania: Option<OpravaOrezania>,
    /// H479: strop toku variantu HLS (b/s) – najvyšší variant, ktorý ho neprekročí; `None` = najvyšší
    pub strop_toku_bps: Option<u64>,
    /// archív: keď sa čas prvého segmentu líši od žiadaného začiatku o viac ako [`NAJVIAC_POSUN_PDT_S`], skončiť pred
    /// sťahovaním chybou [`DruhChyby::CasServera`] (hostiteľ opraví posun času servera)
    pub over_cas_servera: bool,
    /// šetrné tempo prúdu HLS: najviac toľkonásobok rýchlosti pozerania, medzi segmentmi sa čaká (server má pokoj);
    /// `None` = naplno
    pub tempo: Option<u32>,
}

impl Default for VolbyStahovania {
    fn default() -> Self {
        VolbyStahovania {
            najviac_pokusov: 5,
            prva_pauza_ms: 30_000,
            najdlhsia_pauza_ms: 600_000,
            pauza_po_preruseni_ms: 3000,
            pauza_medzi_kandidatmi_ms: 3000,
            stav_kazdych_bajtov: 4 << 20,
            najviac_zoznamu: 4 << 20,
            najviac_nezmenenych: 6,
            prebalenie: VolbyPrebalenia::default(),
            orezat: true,
            oprava_orezania: None,
            strop_toku_bps: None,
            over_cas_servera: false,
            tempo: None,
        }
    }
}

// ------------------------------------------------------------------------------------- vnútro behu

/// Zlyhanie vo vnútri behu.
#[derive(Debug)]
struct Zlyhanie {
    druh: DruhChyby,
    dovod: String,
}

fn zlyhanie(druh: DruhChyby, dovod: impl Into<String>) -> Zlyhanie {
    Zlyhanie { druh, dovod: dovod.into() }
}

fn disk(e: &io::Error) -> Zlyhanie {
    zlyhanie(DruhChyby::Disk, format!("disk: {:?}", e.kind()))
}

/// Výsledok jedného pokusu.
enum Pokus<T> {
    Ok(T),
    /// skúsiť znova po čakaní (`Retry-After`, inak podľa pravidiel)
    Opakuj {
        cakaj_ms: Option<u64>,
        pokrok: bool,
        dovod: String,
    },
    /// človek dal pauzu – spojenie sa zavrelo, po pauze sa pokračuje
    Pauza,
    Zlyhanie(Zlyhanie),
}

/// Slovo zo siete bez adresy: len bezpečné znaky, krátke; ak by sa podobalo na adresu, nič.
fn slovo_bez_adresy(s: &str) -> String {
    if s.contains("://") || s.contains('@') || s.contains('/') {
        return "-".into();
    }
    let t: String =
        s.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.')).take(40).collect();
    if t.trim().is_empty() { "-".into() } else { t.trim().to_string() }
}

/// Neúspešný stav HTTP → pokus.
fn neuspech<T>(h: &HlavickyOdpovede, teraz_s: i64) -> Pokus<T> {
    match h.stav {
        429 | 503 => Pokus::Opakuj {
            cakaj_ms: h.opakovat_po.as_deref().and_then(|v| http::opakovat_po_ms(v, teraz_s)),
            pokrok: false,
            dovod: format!("HTTP {}", h.stav),
        },
        408 | 500 | 502 | 504 => {
            Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: format!("HTTP {}", h.stav) }
        }
        s => Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, format!("HTTP {s}"))),
    }
}

/// Cesty súborov plánu.
#[derive(Debug, Clone)]
struct Cesty {
    /// H479: priečinok a kmeň mena (súbory stôp HLS `<kmen>.s<ID>.cast`)
    kmen: PathBuf,
    vystup: PathBuf,
    stav: PathBuf,
    surovy: PathBuf,
    mkv_docasny: PathBuf,
}

fn pridaj(p: &Path, pripona: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(pripona);
    PathBuf::from(s)
}

fn cesty(plan: &PlanStiahnutia, priecinok: &Path) -> Cesty {
    let vystup = priecinok.join(&plan.meno_suboru);
    let kmen = plan.meno_suboru.rsplit_once('.').map_or(plan.meno_suboru.as_str(), |(k, _)| k);
    let subor = plan.kandidati.first().is_some_and(|k| k.forma == Forma::Subor);
    let surovy = match plan.spracovanie {
        // H471: stiahnutý súbor MKV/MP4 pred prebalením (meno výstupu už má príponu .mkv)
        Spracovanie::Prebalenie if subor => priecinok.join(format!("{kmen}.zdroj.cast")),
        Spracovanie::Prebalenie => priecinok.join(format!("{kmen}.ts.cast")),
        Spracovanie::PrebalenieNeskor => pridaj(&vystup, ".cast"),
    };
    Cesty {
        kmen: priecinok.join(kmen),
        stav: pridaj(&vystup, ".stav"),
        mkv_docasny: pridaj(&vystup, ".cast"),
        surovy,
        vystup,
    }
}

/// Stav behu okrem siete (sieť si požičiava telo odpovede, preto je zvlášť).
struct Kontext<'a> {
    plan: &'a PlanStiahnutia,
    volby: &'a VolbyStahovania,
    zrusit: &'a AtomicBool,
    pauza: &'a AtomicBool,
    udalost: &'a mut dyn FnMut(&Udalost),
    cesty: Cesty,
    stav: StavPokracovania,
    subor: Option<File>,
    forma: Forma,
    zaciatok: Instant,
    posledny_pokrok: Option<Instant>,
    bajtov_na_zaciatku: u64,
    ulozene_bajty: u64,
    segmentov_celkom: Option<u64>,
    teraz_s: i64,
    /// H479: súbory stôp HLS s vydaniami (index = `stav.stopy`)
    subory_stop: Vec<File>,
    /// H479: priamy kandidát presmeroval na zoznam HLS (konečná adresa)
    hls_adresa: Option<TajnaAdresa>,
    /// H479: posun orezania podľa `EXT-X-PROGRAM-DATE-TIME`
    posun_pdt: Option<(i64, bool)>,
    /// koľko pokusov zistiť stopy už bolo (po úspechu ďalší nie je)
    pokusov_stop: usize,
    /// odkedy sa meria tempo: čas a stiahnutý obsah (ms)
    tempo_od: Option<(u64, u64)>,
}

struct Beh<'a, S: SietStiahnutia> {
    siet: &'a mut S,
    k: Kontext<'a>,
}

/// Stiahne plán do priečinka `priecinok`: výstup `plan.meno_suboru`, vedľa neho dočasné súbory a stav. Prerušené
/// sťahovanie (chyba, zrušenie, pád) pokračuje pri ďalšom volaní s rovnakým plánom. `zrusit` ukončí beh
/// (stav ostane), `pauza` zavrie spojenie a čaká. Udalosti idú do `udalost`.
pub fn stiahni<S: SietStiahnutia>(
    siet: &mut S,
    plan: &PlanStiahnutia,
    priecinok: &Path,
    volby: &VolbyStahovania,
    zrusit: &AtomicBool,
    pauza: &AtomicBool,
    udalost: &mut dyn FnMut(&Udalost),
) -> Result<Hotove, ChybaStiahnutia> {
    let forma = plan.kandidati.first().map_or(Forma::Subor, |k| k.forma);
    let mut b = Beh {
        siet,
        k: Kontext {
            plan,
            volby,
            zrusit,
            pauza,
            udalost,
            cesty: cesty(plan, priecinok),
            stav: StavPokracovania::novy(plan.kontrolny_sucet()),
            subor: None,
            forma,
            zaciatok: Instant::now(),
            posledny_pokrok: None,
            bajtov_na_zaciatku: 0,
            ulozene_bajty: 0,
            segmentov_celkom: None,
            teraz_s: 0,
            subory_stop: Vec::new(),
            hls_adresa: None,
            posun_pdt: None,
            pokusov_stop: 0,
            tempo_od: None,
        },
    };
    let vysledok = b.vykonaj();
    let k = &mut b.k;
    k.subor = None;
    k.subory_stop.clear();
    let mut zhrnutie = Zhrnutie {
        druh: plan.druh,
        forma: k.forma,
        stav: "hotovo",
        bajtov: k.stav.bajtov,
        ms: k.zaciatok.elapsed().as_millis() as u64,
        stop_zvuku: 0,
        stop_titulkov: 0,
        preskocenych: 0,
        posun_pdt: k.posun_pdt,
        vystup_mb: 0,
        trvanie_s: 0,
    };
    match vysledok {
        Ok((subor, trvanie_ms, stopy)) => {
            zhrnutie.vystup_mb = fs::metadata(&subor).map_or(0, |m| (m.len() / 1_000_000) as u32);
            zhrnutie.trvanie_s = (trvanie_ms / 1000).max(0) as u32;
            for s in &stopy {
                match (&s.stav, s.druh) {
                    (StavStopy::Preskocena(_), _) => zhrnutie.preskocenych += 1,
                    (StavStopy::Zapisana { .. }, DruhStopy::Zvuk) => zhrnutie.stop_zvuku += 1,
                    (StavStopy::Zapisana { .. }, DruhStopy::Titulky) => zhrnutie.stop_titulkov += 1,
                    _ => {}
                }
            }
            (k.udalost)(&Udalost::Hotovo { subor: subor.clone(), trvanie_ms, stopy: stopy.clone() });
            Ok(Hotove { subor, trvanie_ms, stopy, zhrnutie })
        }
        Err(z) => {
            zhrnutie.stav = z.druh.slovo();
            (k.udalost)(&Udalost::Chyba { druh: z.druh, dovod_bez_adresy: z.dovod.clone() });
            Err(ChybaStiahnutia { druh: z.druh, dovod: z.dovod, zhrnutie })
        }
    }
}

impl<S: SietStiahnutia> Beh<'_, S> {
    fn vykonaj(&mut self) -> Result<(PathBuf, i64, Vec<ZaznamStopy>), Zlyhanie> {
        self.k.priprav()?;
        if !self.k.stav.stiahnute {
            self.stiahni_kandidatov()?;
            self.k.stav.stiahnute = true;
            self.k.uloz_stav()?;
        }
        self.k.subor = None;
        self.k.dokonci()
    }

    // -------------------------------------------------------------------------------- čakanie a pokusy

    /// Čakanie po krokoch s kontrolou zrušenia.
    fn cakaj(&mut self, ms: u64) -> Result<(), Zlyhanie> {
        let mut zostava = ms;
        while zostava > 0 {
            self.k.over_zrusenie()?;
            let krok = zostava.min(KROK_CAKANIA_MS);
            self.siet.cakaj(krok);
            zostava -= krok;
        }
        self.k.over_zrusenie()
    }

    fn pockaj_pauzu(&mut self) -> Result<(), Zlyhanie> {
        while self.k.pauza.load(Ordering::Relaxed) {
            self.k.over_zrusenie()?;
            self.siet.cakaj(KROK_CAKANIA_MS);
        }
        self.k.over_zrusenie()
    }

    /// Opakuje pokus podľa pravidiel šetrnosti: najviac N neúspechov bez pokroku, čakanie `Retry-After`, inak
    /// 30 s, 60 s, 120 s … (najviac 10 min); po prerušení s pokrokom krátka pauza.
    fn s_opakovanim<T>(&mut self, mut pokus: impl FnMut(&mut Self) -> Pokus<T>) -> Result<T, Zlyhanie> {
        let mut neuspechov = 0u32;
        loop {
            self.k.over_zrusenie()?;
            match pokus(self) {
                Pokus::Ok(t) => return Ok(t),
                Pokus::Zlyhanie(z) => return Err(z),
                Pokus::Pauza => self.pockaj_pauzu()?,
                Pokus::Opakuj { cakaj_ms, pokrok, dovod } => {
                    if pokrok {
                        neuspechov = 0;
                    }
                    neuspechov += 1;
                    if neuspechov >= self.k.volby.najviac_pokusov.max(1) {
                        let druh =
                            if dovod.starts_with("HTTP") { DruhChyby::Server } else { DruhChyby::Siet };
                        return Err(zlyhanie(druh, format!("{dovod} – {neuspechov} pokusov")));
                    }
                    let v = self.k.volby;
                    let ms = match cakaj_ms {
                        Some(ms) => ms.min(NAJDLHSI_RETRY_AFTER_MS),
                        None if pokrok => v.pauza_po_preruseni_ms,
                        None => v
                            .prva_pauza_ms
                            .saturating_mul(1u64 << (neuspechov - 1).min(20))
                            .min(v.najdlhsia_pauza_ms),
                    };
                    self.cakaj(ms)?;
                }
            }
        }
    }

    /// Jedna požiadavka s presmerovaniami; telo spracuje `spracuj` (dostane aj konečnú adresu).
    fn poziadavka<T>(
        &mut self,
        adresa: &TajnaAdresa,
        rozsah: Option<Rozsah>,
        mut spracuj: impl FnMut(&mut Kontext<'_>, &HlavickyOdpovede, &mut dyn Read, &TajnaAdresa) -> Pokus<T>,
    ) -> Pokus<T> {
        self.k.teraz_s = self.siet.teraz_unix_s();
        let mut a = adresa.clone();
        for _ in 0..=NAJVIAC_PRESMEROVANI {
            let mut o = match self.siet.ziskaj(&a, rozsah) {
                Ok(o) => o,
                Err(e) => {
                    return Pokus::Opakuj {
                        cakaj_ms: None,
                        pokrok: false,
                        dovod: format!("sieť: {}", slovo_bez_adresy(&e)),
                    };
                }
            };
            let h = o.hlavicky.clone();
            if matches!(h.stav, 301 | 302 | 303 | 307 | 308)
                && let Some(kam) = h.presmerovanie.as_deref()
            {
                let nova = TajnaAdresa::nova(odkaz::rozlis(a.odkaz(), kam.trim()));
                drop(o);
                a = nova;
                continue;
            }
            return spracuj(&mut self.k, &h, &mut *o.telo, &a);
        }
        Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "priveľa presmerovaní"))
    }

    // ------------------------------------------------------------------------------------ kandidáti

    /// Kandidáti po poradí (od uloženého); ďalší len vtedy, keď predošlý nedal nič.
    fn stiahni_kandidatov(&mut self) -> Result<(), Zlyhanie> {
        let n = self.k.plan.kandidati.len();
        if n == 0 {
            return Err(zlyhanie(DruhChyby::Nedostupne, "plán bez adresy"));
        }
        let mut i = self.k.stav.kandidat.min(n - 1);
        loop {
            let kand = self.k.plan.kandidati[i].clone();
            self.k.forma = kand.forma;
            self.k.stav.kandidat = i;
            let r = if kand.forma.priamo() && !self.k.stav.hls {
                match self.stiahni_priamo(&kand) {
                    // H479: priamy kandidát presmeroval na zoznam HLS – pokračuje sa ako HLS
                    Err(_) if self.k.hls_adresa.is_some() => {
                        let a = self.k.hls_adresa.take().unwrap_or_else(|| kand.adresa.clone());
                        self.k.stav.hls = true;
                        self.k.skrat(0)?;
                        self.k.uloz_stav()?;
                        self.stiahni_hls_adresu(a)
                    }
                    r => r,
                }
            } else if kand.forma.priamo() {
                self.stiahni_hls_adresu(kand.adresa.clone())
            } else {
                self.stiahni_hls(&kand)
            };
            let nic = self.k.stav.bajtov == 0 && self.k.stav.segmentov == 0;
            match r {
                Ok(()) => return Ok(()),
                Err(z) if z.druh == DruhChyby::Nedostupne && nic && i + 1 < n => {
                    i += 1;
                    self.k.stav =
                        StavPokracovania { kandidat: i, ..StavPokracovania::novy(self.k.stav.plan) };
                    self.k.skrat(0)?;
                    self.k.uloz_stav()?;
                    self.cakaj(self.k.volby.pauza_medzi_kandidatmi_ms)?;
                }
                Err(z) if z.druh == DruhChyby::Nedostupne && !nic => {
                    return Err(zlyhanie(DruhChyby::Server, z.dovod));
                }
                Err(z) => return Err(z),
            }
        }
    }

    // ----------------------------------------------------------------------------------- priamy súbor

    fn stiahni_priamo(&mut self, kand: &Kandidat) -> Result<(), Zlyhanie> {
        self.s_opakovanim(|b| b.pokus_priamo(kand))
    }

    fn pokus_priamo(&mut self, kand: &Kandidat) -> Pokus<()> {
        let od = self.k.stav.bajtov;
        if od > 0 && self.k.stav.celkom.is_some_and(|c| od >= c) {
            return Pokus::Ok(());
        }
        let rozsah = (od > 0).then_some(Rozsah { od, po: None });
        let forma = kand.forma;
        self.poziadavka(&kand.adresa, rozsah, |k, h, telo, a| {
            let p = k.prijmi_priamo(h, telo, od, forma);
            if k.hls_adresa.is_some() {
                k.hls_adresa = Some(a.clone());
            }
            p
        })
    }

    // -------------------------------------------------------------------------------------------- HLS

    /// Zoznam HLS: hlavný → variant s najvyšším tokom → mediálny. Vráti zoznam a čas začiatku načítania.
    fn nacitaj_zoznam(&mut self, adresa: &mut TajnaAdresa) -> Result<(MedialnyZoznam, u64), Zlyhanie> {
        for _ in 0..2 {
            let t = self.siet.teraz_ms();
            let a = adresa.clone();
            let (telo, konecna) = self.s_opakovanim(|b| b.pokus_text(&a))?;
            let text = String::from_utf8_lossy(&telo);
            if !text.trim_start_matches('\u{feff}').trim_start().starts_with("#EXTM3U") {
                return Err(zlyhanie(DruhChyby::Nedostupne, "odpoveď nie je zoznam HLS"));
            }
            match hls::rozober_zhovievavo(&text, konecna.odkaz()) {
                Ok(Hls::Medialny(z)) => {
                    *adresa = konecna;
                    return Ok((z, t));
                }
                Ok(Hls::Hlavny(h)) => {
                    let v = crate::hls_vydania::vyber_variant(&h, self.k.volby.strop_toku_bps)
                        .ok_or_else(|| zlyhanie(DruhChyby::Nedostupne, "hlavný zoznam bez variantu"))?;
                    *adresa = TajnaAdresa::nova(v.adresa.clone());
                }
                Err(_) => return Err(zlyhanie(DruhChyby::Nedostupne, "zoznam HLS sa nedá rozložiť")),
            }
        }
        Err(zlyhanie(DruhChyby::Nedostupne, "hlavný zoznam odkazuje na hlavný zoznam"))
    }

    fn pokus_text(&mut self, a: &TajnaAdresa) -> Pokus<(Vec<u8>, TajnaAdresa)> {
        self.poziadavka(a, None, |k, h, telo, konecna| {
            if h.stav != 200 {
                return neuspech(h, k.teraz_s);
            }
            let najviac = k.volby.najviac_zoznamu;
            let mut v = Vec::new();
            match telo.take(najviac as u64 + 1).read_to_end(&mut v) {
                Ok(_) if v.len() > najviac => {
                    Pokus::Zlyhanie(zlyhanie(DruhChyby::Obsah, "priveľký zoznam HLS"))
                }
                Ok(_) => Pokus::Ok((v, konecna.clone())),
                Err(_) => Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: "prerušený zoznam".into() },
            }
        })
    }

    fn stiahni_hls(&mut self, kand: &Kandidat) -> Result<(), Zlyhanie> {
        self.stiahni_hls_adresu(kand.adresa.clone())
    }

    /// Pôvodná cesta H467: jeden mediálny zoznam so segmentmi MPEG-TS (zvuk vo variante).
    fn stiahni_hls_jeden(
        &mut self,
        adresa: TajnaAdresa,
        z: MedialnyZoznam,
        nacitane_ms: u64,
    ) -> Result<(), Zlyhanie> {
        let (mut adresa, mut z, mut nacitane_ms) = (adresa, z, nacitane_ms);
        let potrebne_ms = self.k.plan.okno.map(|o| o.trvanie_s().max(0) as u64 * 1000);
        let mut nezmenenych = 0u32;
        loop {
            if z.segmenty.iter().any(|s| s.sifrovanie.is_some()) {
                return Err(zlyhanie(DruhChyby::Obsah, "šifrované HLS zatiaľ nie"));
            }
            if z.segmenty.iter().any(|s| s.inicializacia.is_some()) {
                return Err(zlyhanie(DruhChyby::Obsah, "zoznam HLS zmenil formát na fMP4"));
            }
            if !z.zivy() {
                self.k.segmentov_celkom = Some(z.segmenty.len() as u64);
            }
            let posledny = self.k.stav.segment;
            let nove: Vec<Segment> =
                z.segmenty.iter().filter(|s| posledny.is_none_or(|p| s.cislo > p)).cloned().collect();
            if nove.is_empty() {
                nezmenenych += 1;
            } else {
                nezmenenych = 0;
            }
            for s in nove {
                let prvy = self.k.stav.segmentov == 0;
                let pred = self.k.stav.bajtov;
                self.s_opakovanim(|b| b.pokus_segment(&s, prvy))?;
                if s.nespojitost && pred > 0 {
                    self.k.stav.nespojitosti.push(pred);
                }
                self.k.stav.segment = Some(s.cislo);
                self.k.stav.segmentov += 1;
                self.k.stav.trvanie_ms += s.trvanie_ns / 1_000_000;
                self.k.uloz_stav()?;
                self.k.pokrok(true);
                self.drz_tempo()?;
                if potrebne_ms.is_some_and(|p| self.k.stav.trvanie_ms >= p) {
                    return Ok(());
                }
            }
            if self.k.stav.segmentov == 0 && !z.zivy() {
                return Err(zlyhanie(DruhChyby::Nedostupne, "prázdny zoznam HLS"));
            }
            if !z.zivy() || nezmenenych >= self.k.volby.najviac_nezmenenych.max(1) {
                if self.k.stav.segmentov == 0 {
                    return Err(zlyhanie(DruhChyby::Nedostupne, "zoznam HLS bez segmentov"));
                }
                return Ok(());
            }
            // obnova zoznamu bez ENDLIST najviac raz za cieľovú dĺžku segmentu
            let o = nacitane_ms + z.cielove_trvanie_s.max(1) * 1000;
            let teraz = self.siet.teraz_ms();
            if teraz < o {
                self.cakaj(o - teraz)?;
            }
            (z, nacitane_ms) = self.nacitaj_zoznam(&mut adresa)?;
        }
    }

    /// Šetrné tempo: keď je stiahnutého obsahu viac, než dovolí [`VolbyStahovania::tempo`], počká (bez spojenia).
    fn drz_tempo(&mut self) -> Result<(), Zlyhanie> {
        let Some(tempo) = self.k.volby.tempo.filter(|t| *t > 0) else { return Ok(()) };
        let (teraz, obsah) = (self.siet.teraz_ms(), self.k.stav.trvanie_ms);
        let (t0, o0) = *self.k.tempo_od.get_or_insert((teraz, obsah));
        let ma_trvat = obsah.saturating_sub(o0) / u64::from(tempo);
        let trva = teraz.saturating_sub(t0);
        if trva > ma_trvat + ZDRZANIE_TEMPA_MS {
            // po pauze alebo výpadku sa zameškané nedobieha
            self.k.tempo_od = Some((teraz, obsah));
        } else if ma_trvat > trva {
            self.cakaj(ma_trvat - trva)?;
        }
        Ok(())
    }

    fn pokus_segment(&mut self, s: &Segment, prvy: bool) -> Pokus<()> {
        let zac = self.k.stav.bajtov;
        if let Err(z) = self.k.skrat(zac) {
            return Pokus::Zlyhanie(z);
        }
        let rozsah = s.rozsah.map(|(dlzka, posun)| Rozsah { od: posun, po: Some(posun + dlzka.max(1) - 1) });
        let adresa = TajnaAdresa::nova(s.adresa.clone());
        self.poziadavka(&adresa, rozsah, |k, h, telo, _| {
            k.prijmi_segment(h, telo, rozsah.is_some(), prvy, zac)
        })
    }
}

/// Súbor s rovnakým menom mohol pribudnúť počas sťahovania: premenovanie by ho vo Windows aj Linuxe prepísalo.
fn volne_meno(cesta: &Path) -> PathBuf {
    if !cesta.exists() {
        return cesta.into();
    }
    let cast = |c: Option<&std::ffi::OsStr>| c.unwrap_or_default().to_string_lossy().into_owned();
    let (kmen, pripona) = (cast(cesta.file_stem()), cast(cesta.extension()));
    let ine = |i: u32| cesta.with_file_name(format!("{kmen} ({i}).{pripona}"));
    (2..).map(ine).find(|p| !p.exists()).unwrap_or_else(|| cesta.into())
}

// ---------------------------------------------------------------------------------- kontext: súbory

impl Kontext<'_> {
    fn over_zrusenie(&self) -> Result<(), Zlyhanie> {
        if self.zrusit.load(Ordering::Relaxed) {
            return Err(zlyhanie(DruhChyby::Zrusene, "zrušené"));
        }
        Ok(())
    }

    fn uloz_stav(&mut self) -> Result<(), Zlyhanie> {
        if let Some(f) = self.subor.as_mut() {
            f.flush().map_err(|e| disk(&e))?;
        }
        let druh = if self.forma.priamo() && !self.stav.hls { "subor" } else { "hls" };
        self.stav.uloz(&self.cesty.stav, druh, self.forma.slovo()).map_err(|e| disk(&e))?;
        self.ulozene_bajty = self.stav.bajtov;
        Ok(())
    }

    /// Nastaví dĺžku surového súboru (odreže neúplný segment, začne odznova) a pozíciu zápisu na koniec.
    fn skrat(&mut self, n: u64) -> Result<(), Zlyhanie> {
        let f =
            self.subor.as_mut().ok_or_else(|| zlyhanie(DruhChyby::Disk, "dočasný súbor nie je otvorený"))?;
        f.set_len(n).map_err(|e| disk(&e))?;
        f.seek(SeekFrom::Start(n)).map_err(|e| disk(&e))?;
        self.stav.bajtov = n;
        // server bez Range začína odznova – od posledného uloženia sa ráta najviac z toho, čo v súbore ostalo
        self.ulozene_bajty = self.ulozene_bajty.min(n);
        if n == 0 {
            self.stav.celkom = None;
        }
        Ok(())
    }

    fn otvor_surovy(&mut self, n: u64) -> Result<(), Zlyhanie> {
        let f = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.cesty.surovy)
            .map_err(|e| disk(&e))?;
        self.subor = Some(f);
        self.skrat(n)
    }

    /// Načíta stav (pokračovanie) alebo začne odznova.
    fn priprav(&mut self) -> Result<(), Zlyhanie> {
        let sucet = self.plan.kontrolny_sucet();
        let dlzka = fs::metadata(&self.cesty.surovy).ok().map(|m| m.len());
        let nacitany = StavPokracovania::nacitaj(&self.cesty.stav)
            .filter(|s| s.plan == sucet && s.kandidat < self.plan.kandidati.len());
        // H479: HLS s vydaniami – platí, keď súbory stôp majú aspoň dĺžku zo stavu
        if let Some(s) = nacitany.clone().filter(|s| !s.stopy.is_empty()) {
            let ok = s.stopy.iter().all(|t| {
                fs::metadata(pridaj(&self.cesty.kmen, &format!(".s{}.cast", t.id)))
                    .is_ok_and(|m| m.len() >= t.bajtov)
                    || t.bajtov == 0
            });
            if ok {
                self.forma = self.plan.kandidati[s.kandidat].forma;
                self.stav = s;
                let bajtov = self.stav.bajtov;
                self.otvor_surovy(0)?;
                self.stav.bajtov = bajtov;
                self.bajtov_na_zaciatku = bajtov;
                self.ulozene_bajty = bajtov;
                return Ok(());
            }
        }
        if let (Some(mut s), Some(d)) = (nacitany.filter(|s| s.stopy.is_empty()), dlzka) {
            let priamo = self.plan.kandidati[s.kandidat].forma.priamo() && !s.hls;
            // priamy súbor sa len pripája – platí skutočná dĺžka; HLS: koniec posledného celého segmentu
            let platny = if priamo && !s.stiahnute { true } else { d >= s.bajtov };
            if platny {
                if priamo && !s.stiahnute {
                    s.bajtov = d;
                }
                self.forma = self.plan.kandidati[s.kandidat].forma;
                let n = s.bajtov;
                self.stav = s;
                self.otvor_surovy(n)?;
                self.bajtov_na_zaciatku = n;
                self.ulozene_bajty = n;
                return Ok(());
            }
        }
        if self.cesty.vystup.exists() {
            return Err(zlyhanie(DruhChyby::Existuje, "výstupný súbor už existuje"));
        }
        self.stav = StavPokracovania::novy(sucet);
        self.otvor_surovy(0)?;
        self.uloz_stav()
    }

    fn pokrok(&mut self, vzdy: bool) {
        let teraz = Instant::now();
        if !vzdy
            && self.posledny_pokrok.is_some_and(|p| teraz.duration_since(p).as_millis() < POKROK_KAZDYCH_MS)
        {
            return;
        }
        self.posledny_pokrok = Some(teraz);
        let s = self.zaciatok.elapsed().as_secs_f64().max(1e-3);
        let bajtov = self.stav.bajtov;
        let rychlost_bps = (bajtov.saturating_sub(self.bajtov_na_zaciatku) as f64 * 8.0 / s) as u64;
        let u = Udalost::Pokrok {
            bajtov,
            celkom: self.stav.celkom,
            segment: self.stav.segmentov,
            segmentov: self.segmentov_celkom,
            rychlost_bps,
        };
        (self.udalost)(&u);
        self.ohlas_stopy_suboru();
    }

    /// Oznámi stopy, ktoré sa sťahujú (podľa výberu používateľa).
    fn ohlas_stopy(&mut self, stopy: Vec<StopaZdroja>) {
        let pv = &self.volby.prebalenie;
        let v = stopy
            .into_iter()
            .filter(|s| pv.vyber.berie(s.id) && (!pv.len_zvuk || s.druh == Some(crate::mkv::DruhMkv::Zvuk)))
            .collect();
        self.pokusov_stop = STOPY_Z_BAJTOV.len();
        (self.udalost)(&Udalost::Stopy(v));
    }

    /// Stopy z už stiahnutého začiatku jedného súboru alebo prúdu.
    fn ohlas_stopy_suboru(&mut self) {
        let Some(&treba) = STOPY_Z_BAJTOV.get(self.pokusov_stop) else { return };
        if !self.stav.stopy.is_empty() || self.stav.bajtov < treba {
            return;
        }
        self.pokusov_stop += 1;
        let mut z = Vec::new();
        let precitane = File::open(&self.cesty.surovy).and_then(|f| f.take(treba).read_to_end(&mut z));
        if precitane.is_ok()
            && let Ok(s) = sonda_stop(&z, self.stav.celkom)
        {
            self.ohlas_stopy(s.stopy);
        }
    }

    /// Zápis prijatých bajtov do surového súboru.
    fn zapis(&mut self, d: &[u8]) -> Result<(), Zlyhanie> {
        let f =
            self.subor.as_mut().ok_or_else(|| zlyhanie(DruhChyby::Disk, "dočasný súbor nie je otvorený"))?;
        f.write_all(d).map_err(|e| disk(&e))?;
        self.stav.bajtov += d.len() as u64;
        Ok(())
    }

    /// Odpoveď na požiadavku priameho súboru od bajtu `od`.
    fn prijmi_priamo(
        &mut self,
        h: &HlavickyOdpovede,
        telo: &mut dyn Read,
        od: u64,
        forma: Forma,
    ) -> Pokus<()> {
        let odznova = |k: &mut Self, dovod: &str| match k.skrat(0) {
            Ok(()) => Pokus::Opakuj {
                cakaj_ms: Some(k.volby.pauza_po_preruseni_ms),
                pokrok: false,
                dovod: dovod.to_string(),
            },
            Err(z) => Pokus::Zlyhanie(z),
        };
        let celkom = match h.stav {
            200 => {
                // server Range nevie (alebo ho ignoroval) – začína sa odznova
                if od > 0
                    && let Err(z) = self.skrat(0)
                {
                    return Pokus::Zlyhanie(z);
                }
                h.dlzka
            }
            206 => match h.rozsah.as_deref().and_then(http::rozsah_obsahu) {
                Some(RozsahObsahu::Usek { od: o, celkom, .. }) if o == od => {
                    if let (Some(c0), Some(c)) = (self.stav.celkom, celkom)
                        && c0 != c
                    {
                        return odznova(self, "súbor na serveri sa zmenil");
                    }
                    celkom.or(self.stav.celkom)
                }
                _ => return odznova(self, "zlý Content-Range"),
            },
            416 => {
                return match h.rozsah.as_deref().and_then(http::rozsah_obsahu) {
                    Some(RozsahObsahu::Nesplnitelny { celkom }) if celkom != od => {
                        odznova(self, "súbor na serveri sa zmenil")
                    }
                    _ if od > 0 => {
                        self.stav.celkom = Some(od);
                        Pokus::Ok(())
                    }
                    _ => Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "HTTP 416")),
                };
            }
            _ => return neuspech(h, self.teraz_s),
        };
        if self.stav.bajtov == 0
            && h.typ.as_deref().is_some_and(|t| t.trim().to_ascii_lowercase().starts_with("text/"))
        {
            return Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "odpoveď je text, nie prúd"));
        }
        self.stav.celkom = celkom;
        let mut buf = vec![0u8; KUS];
        let mut prijate = 0u64;
        loop {
            if let Err(z) = self.over_zrusenie() {
                let _ = self.uloz_stav();
                return Pokus::Zlyhanie(z);
            }
            if self.pauza.load(Ordering::Relaxed) {
                return match self.uloz_stav() {
                    Ok(()) => Pokus::Pauza,
                    Err(z) => Pokus::Zlyhanie(z),
                };
            }
            let n = match telo.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = self.uloz_stav();
                    return Pokus::Opakuj {
                        cakaj_ms: None,
                        pokrok: prijate > 0,
                        dovod: "prerušené spojenie".into(),
                    };
                }
            };
            // H479: archív presmeroval na zoznam HLS (konečnú adresu doplní volajúci)
            if self.stav.bajtov == 0 && prijate == 0 && crate::hls_vydania::je_zoznam_hls(&buf[..n]) {
                self.hls_adresa = Some(TajnaAdresa::nova(String::new()));
                return Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "zoznam HLS"));
            }
            if forma.ts() && self.stav.bajtov == 0 && buf[0] != 0x47 {
                return Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "obsah nie je MPEG-TS"));
            }
            if let Err(z) = self.zapis(&buf[..n]) {
                return Pokus::Zlyhanie(z);
            }
            prijate += n as u64;
            if self.stav.bajtov - self.ulozene_bajty >= self.volby.stav_kazdych_bajtov
                && let Err(z) = self.uloz_stav()
            {
                return Pokus::Zlyhanie(z);
            }
            self.pokrok(false);
        }
        if let Err(z) = self.uloz_stav() {
            return Pokus::Zlyhanie(z);
        }
        if celkom.is_some_and(|c| self.stav.bajtov < c) {
            return Pokus::Opakuj {
                cakaj_ms: None,
                pokrok: prijate > 0,
                dovod: "spojenie skončilo predčasne".into(),
            };
        }
        if self.stav.bajtov == 0 {
            return Pokus::Zlyhanie(zlyhanie(DruhChyby::Nedostupne, "prázdna odpoveď"));
        }
        self.pokrok(true);
        Pokus::Ok(())
    }

    /// Odpoveď na segment HLS; neúplný segment sa odreže (pokračuje sa od hranice segmentu).
    fn prijmi_segment(
        &mut self,
        h: &HlavickyOdpovede,
        telo: &mut dyn Read,
        s_rozsahom: bool,
        prvy: bool,
        zac: u64,
    ) -> Pokus<()> {
        match (h.stav, s_rozsahom) {
            (200, false) | (206, true) => {}
            (200, true) => {
                return Pokus::Zlyhanie(zlyhanie(DruhChyby::Obsah, "server nevie Range pre EXT-X-BYTERANGE"));
            }
            _ => return neuspech(h, self.teraz_s),
        }
        let mut buf = vec![0u8; KUS];
        let vrat = |k: &mut Self, p: Pokus<()>| match k.skrat(zac) {
            Ok(()) => p,
            Err(z) => Pokus::Zlyhanie(z),
        };
        loop {
            if let Err(z) = self.over_zrusenie() {
                return vrat(self, Pokus::Zlyhanie(z));
            }
            if self.pauza.load(Ordering::Relaxed) {
                return vrat(self, Pokus::Pauza);
            }
            let n = match telo.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let p =
                        Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: "prerušený segment".into() };
                    return vrat(self, p);
                }
            };
            if self.stav.bajtov == zac && buf[0] != 0x47 {
                let druh = if prvy { DruhChyby::Nedostupne } else { DruhChyby::Obsah };
                return vrat(self, Pokus::Zlyhanie(zlyhanie(druh, "segment nie je MPEG-TS")));
            }
            if let Err(z) = self.zapis(&buf[..n]) {
                return Pokus::Zlyhanie(z);
            }
            self.pokrok(false);
        }
        let prijate = self.stav.bajtov - zac;
        if h.dlzka.is_some_and(|d| prijate < d) {
            let p =
                Pokus::Opakuj { cakaj_ms: None, pokrok: false, dovod: "segment skončil predčasne".into() };
            return vrat(self, p);
        }
        Pokus::Ok(())
    }

    // ------------------------------------------------------------------------------------- dokončenie

    /// Prebalenie alebo premenovanie, zmazanie dočasných súborov.
    fn dokonci(&mut self) -> Result<(PathBuf, i64, Vec<ZaznamStopy>), Zlyhanie> {
        let mut c = self.cesty.clone();
        let vysledok = match self.plan.spracovanie {
            Spracovanie::PrebalenieNeskor => {
                c.vystup = volne_meno(&c.vystup);
                fs::rename(&c.surovy, &c.vystup).map_err(|e| disk(&e))?;
                (0, Vec::new())
            }
            Spracovanie::Prebalenie => {
                let (trvanie, stopy) = self.prebal_s_kontrolou()?;
                c.vystup = volne_meno(&c.vystup);
                fs::rename(&c.mkv_docasny, &c.vystup).map_err(|e| disk(&e))?;
                let _ = fs::remove_file(&c.surovy);
                self.zmaz_stopy();
                (trvanie, stopy)
            }
        };
        let _ = fs::remove_file(&c.stav);
        Ok((c.vystup, vysledok.0, vysledok.1))
    }

    /// Prebalenie s kontrolou, že sa stiahnutý obsah nestratil: zapísané údaje majú zodpovedať prijatým. Keď
    /// nezodpovedajú, skúsi sa ešte bez orezania; keď ani tak, beh skončí chybou a **stiahnuté údaje ostanú** –
    /// ďalší pokus ich len znova poskladá, zo servera nič nesťahuje.
    fn prebal_s_kontrolou(&mut self) -> Result<(i64, Vec<ZaznamStopy>), Zlyhanie> {
        let orezat = self.volby.orezat && self.plan.orezanie.is_some();
        let s = self.prebal(orezat)?;
        if self.zodpoveda(&s, orezat) {
            return Ok((s.trvanie_ms, s.stopy));
        }
        if orezat {
            let s = self.prebal(false)?;
            if self.zodpoveda(&s, false) {
                return Ok((s.trvanie_ms, s.stopy));
            }
        }
        let _ = fs::remove_file(&self.cesty.mkv_docasny);
        Err(zlyhanie(
            DruhChyby::Prebalenie,
            "zo stiahnutých údajov vyšiel oveľa kratší záznam – údaje ostali uložené, nič sa nestratilo",
        ))
    }

    /// Zapísala sa aspoň [`NAJMENEJ_ZAPISANE`] časť prijatých údajov vybraných stôp (pri orezaní úmerne jeho dĺžke)?
    /// Meria sa obsah, nie časové značky ani veľkosť súboru – značky pri skoku klamú, veľkosť skresľuje výplň prúdu.
    fn zodpoveda(&self, s: &Suhrn, orezane: bool) -> bool {
        let podiel = match (self.plan.okno, self.plan.orezanie) {
            (Some(okno), Some(o)) if orezane => {
                let okno_s = okno.trvanie_s().max(1) as f64;
                ((o.koniec_s.min(okno_s) - o.zaciatok_s.max(0.0)) / okno_s).clamp(0.0, 1.0)
            }
            _ => 1.0,
        };
        s.blokov > 0 && s.zapisanych_b as f64 >= NAJMENEJ_ZAPISANE * podiel * s.prijatych_b as f64
    }

    /// Surový TS → MKV (s nespojitosťami HLS a orezaním archívu).
    fn prebal(&mut self, orezat: bool) -> Result<Suhrn, Zlyhanie> {
        let mut volby = self.volby.prebalenie.clone();
        if volby.nazov.is_none() && !self.plan.nazov.is_empty() {
            volby.nazov = Some(self.plan.nazov.clone());
        }
        volby.datum_unix_s = volby.datum_unix_s.or(self.plan.datum_unix_s);
        // H479: vlastné značky titulu (názov, rok, TMDB, seriál, archív TV)
        if volby.znacky.is_none() && !self.plan.znacky.prazdne() {
            volby.znacky = Some(self.plan.znacky.clone());
        }
        if !self.stav.stopy.is_empty() {
            if !orezat
                && let Some(o) = self.plan.orezanie
                && volby.kapitoly.znacky.is_empty()
            {
                volby.kapitoly.znacky =
                    kapitoly::znacky_archivu(oprava_pdt(self.plan, o, self.stav.pdt_ms).0);
            }
            return self.zluc_stopy(volby, orezat);
        }
        if orezat && let Some(o) = self.plan.orezanie {
            let o = match self.volby.oprava_orezania {
                Some(f) => f(self.plan, o, prvy_pts_suboru(&self.cesty.surovy)),
                None => o,
            };
            volby.zaciatok_s = Some(o.zaciatok_s);
            volby.koniec_s = Some(o.koniec_s);
        }
        // H471: archív nahraný s predstihom a presahom (bez orezania) – kapitoly na začiatku relácie a pri presahu
        if !orezat
            && let Some(o) = self.plan.orezanie
            && volby.kapitoly.znacky.is_empty()
        {
            volby.kapitoly.znacky = kapitoly::znacky_archivu(o);
        }
        if !je_ts(&self.cesty.surovy) {
            return self.prebal_subor(volby);
        }
        let mut vstup = File::open(&self.cesty.surovy).map_err(|e| disk(&e))?;
        let vystup = File::create(&self.cesty.mkv_docasny).map_err(|e| disk(&e))?;
        let mut p = Prebalovac::novy(BufWriter::new(vystup), volby);
        let chyba_p = |e: orchidea_jadro::Chyba| zlyhanie(DruhChyby::Prebalenie, format!("prebalenie: {e}"));
        let mut buf = vec![0u8; KUS];
        let mut pos = 0u64;
        let mut nesp = self.stav.nespojitosti.clone();
        nesp.sort_unstable();
        let mut nesp = nesp.into_iter().peekable();
        loop {
            if self.zrusit.load(Ordering::Relaxed) {
                drop(p);
                let _ = fs::remove_file(&self.cesty.mkv_docasny);
                return Err(zlyhanie(DruhChyby::Zrusene, "zrušené počas prebalenia"));
            }
            let n = match vstup.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(disk(&e)),
            };
            let mut kus = &buf[..n];
            while let Some(&h) = nesp.peek() {
                if h < pos {
                    nesp.next();
                    continue;
                }
                if h >= pos + kus.len() as u64 {
                    break;
                }
                let k = (h - pos) as usize;
                p.pridaj(&kus[..k]).map_err(chyba_p)?;
                p.nespojitost().map_err(chyba_p)?;
                kus = &kus[k..];
                pos = h;
                nesp.next();
            }
            p.pridaj(kus).map_err(chyba_p)?;
            pos += kus.len() as u64;
            if p.hotovo() {
                break;
            }
        }
        let skoncil_skor = p.hotovo();
        let (w, mut suhrn) = p.dokonci().map_err(chyba_p)?;
        if skoncil_skor {
            // za koncom relácie sa nečíta – nedočítaný zvyšok patrí do kontroly objemu
            suhrn.prijatych_b += self.stav.bajtov.saturating_sub(pos);
        }
        let f = w.into_inner().map_err(|e| disk(e.error()))?;
        f.sync_all().map_err(|e| disk(&e))?;
        Ok(suhrn)
    }
}

impl Kontext<'_> {
    /// H471: stiahnutý súbor MKV alebo MP4 → MKV (výber stôp, mená, príznaky, kapitoly).
    fn prebal_subor(&mut self, volby: VolbyPrebalenia) -> Result<Suhrn, Zlyhanie> {
        let chyba_p = |e: orchidea_jadro::Chyba| zlyhanie(DruhChyby::Prebalenie, format!("prebalenie: {e}"));
        let zdroj = orchidea_media::zdroj::SuborovyZdroj::otvor(&self.cesty.surovy).map_err(chyba_p)?;
        let vystup = File::create(&self.cesty.mkv_docasny).map_err(|e| disk(&e))?;
        let vysledok = crate::subory::prebal_subor(zdroj, BufWriter::new(vystup), &volby, Some(self.zrusit));
        if self.zrusit.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&self.cesty.mkv_docasny);
            return Err(zlyhanie(DruhChyby::Zrusene, "zrušené počas prebalenia"));
        }
        let (w, suhrn) = vysledok.map_err(chyba_p)?;
        let f = w.into_inner().map_err(|e| disk(e.error()))?;
        f.sync_all().map_err(|e| disk(&e))?;
        Ok(suhrn)
    }
}

/// Súbor začína synchronizačným bajtom MPEG-TS (0x47) – inak ide o súbor MKV alebo MP4.
fn je_ts(cesta: &Path) -> bool {
    let mut b = [0u8; 1];
    File::open(cesta).and_then(|mut f| f.read_exact(&mut b)).is_ok() && b[0] == 0x47
}

/// Prvý PTS (tiky 90 kHz) zvuku alebo videa na začiatku súboru MPEG-TS (ISO/IEC 13818-1 §2.4.3.6–7) – pre háčik
/// opravy orezania.
pub fn prvy_pts_suboru(cesta: &Path) -> Option<i64> {
    let mut d = Vec::new();
    File::open(cesta).ok()?.take(HLADANIE_PTS as u64).read_to_end(&mut d).ok()?;
    prvy_pts(&d)
}

/// Prvý PTS v bajtoch MPEG-TS.
pub fn prvy_pts(d: &[u8]) -> Option<i64> {
    let zac = (0..d.len().min(188)).find(|&i| d[i] == 0x47 && d.get(i + 188).is_none_or(|&b| b == 0x47))?;
    for p in d[zac..].chunks_exact(188) {
        if p[0] != 0x47 || p[1] & 0x40 == 0 {
            continue;
        }
        let afc = (p[3] >> 4) & 3;
        if afc & 1 == 0 {
            continue;
        }
        let mut i = 4;
        if afc & 2 != 0 {
            i += 1 + p[4] as usize;
        }
        let pl = p.get(i..)?;
        if pl.len() < 14 || pl[..3] != [0, 0, 1] || !(0xC0..=0xEF).contains(&pl[3]) || pl[7] & 0x80 == 0 {
            continue;
        }
        let b = &pl[9..14];
        let pts = (i64::from(b[0] >> 1) & 7) << 30
            | i64::from(b[1]) << 22
            | (i64::from(b[2]) >> 1) << 15
            | i64::from(b[3]) << 7
            | i64::from(b[4]) >> 1;
        return Some(pts);
    }
    None
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozsah_hlavicka() {
        assert_eq!(Rozsah { od: 100, po: None }.hlavicka(), "bytes=100-");
        assert_eq!(Rozsah { od: 0, po: Some(187) }.hlavicka(), "bytes=0-187");
    }

    #[test]
    fn slovo_siete_bez_adresy() {
        assert_eq!(slovo_bez_adresy("spojenie odmietnuté"), "spojenie odmietnuté");
        assert_eq!(slovo_bez_adresy("http://a:b@127.0.0.1/x"), "-");
        assert_eq!(slovo_bez_adresy(""), "-");
    }

    #[test]
    fn zhrnutie_riadok() {
        let z = Zhrnutie {
            druh: DruhStiahnutia::Archiv,
            forma: Forma::Php,
            stav: "hotovo",
            bajtov: 10,
            ms: 20,
            stop_zvuku: 2,
            stop_titulkov: 1,
            preskocenych: 1,
            posun_pdt: None,
            vystup_mb: 0,
            trvanie_s: 0,
        };
        assert_eq!(
            z.riadok(),
            "STIAHNUTIE druh=archiv forma=php stav=hotovo bajtov=10 ms=20 stop_zvuku=2 stop_titulkov=1 preskocenych=1"
        );
    }
}
