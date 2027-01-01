//! **H373 (vlákno A, 22. 12. 2026) – štartovacia obrazovka (obrazovka štartu) namiesto čiernej obrazovky a obrazovky
//! merania.** Vlastník 22. 12. (X96 Max Plus, obraz u používateľa `rezim=pouzivatel`, nový kľúč): po logu výrobcu asi
//! 3 minúty čierna obrazovka, potom na sekundu stavová obrazovka merača („meranie“) a až potom Domov. Rodina musí
//! vidieť, že sa krabička štartuje a nie je pokazená.
//!
//! Čo tu je (čistá logika a kreslenie – skúšky bez krabičky):
//!
//! - [`vyber_obrazovky`] – čo KLÍČ kreslí, keď obrazovku drží on: v režime používateľa **nikdy stavovú obrazovku
//!   merača**, len obrazovku štartu; na vývojových krabičkách obrazovka štartu namiesto čiernej, kým sa spúšťa Domov
//!   (stavová obrazovka ostáva tam, kde bola – meranie a pokusy vlastníka);
//! - [`vyber_textu`] a [`texty`] – „Štartuje…“, pri prvom štarte kľúča „Pripravujem krabičku…“ s poznámkou, že je to len
//!   raz, a pri neobvykle dlhom štarte upokojenie; jazyk zo `SKLENIK.TXT` (sk, cs, en);
//! - [`nakresli`] – obrázok štartu ([`OBRAZOK`], vymeniteľný súbor `grafika/start/start.png` vložený pri zostavení),
//!   bez neho (alebo pri chybe súboru) kvet ORCHIDEE kreslený kódom ([`orchidea_vzhlad::znak`]); riadok textu, tenký
//!   pás priebehu (podiel hotových fáz štartu, koniec pásu jemne tepe raz za 2 s – nie animácia) a poznámka.
//!   **Chladne:** prekreslí sa najviac raz za sekundu a na obrazovku idú len zmenené riadky (`Displej::ukaz`); obrázok
//!   sa dekóduje a zmenší raz za rozmer obrazovky a po štarte Domova sa pamäť uvoľní ([`uvolni`]);
//! - [`FazyStartu`] – riadky denníka `START_FAZA faza=… ms=… od_jadra_ms=…` od jadra po Domov (bez súkromných údajov;
//!   H378: kľúč `faza=` – `meno=` čierna skrinka skrýva ako citlivý);
//!   [`StopkyKroku`] – pomalé úseky hlavnej slučky pred Domovom (`START_FAZA faza=slucka_<úsek>`), aby ďalšia
//!   skúška ukázala, čo trvá minúty;
//! - [`prvy_start`] – je to prvý štart kľúča? Značka `ORCHIDEA/START/PRVY_START.TXT` na 2. oddiele (zapíše ju KLÍČ po
//!   prvom obraze Domova); kým sa nezistí, platí „Štartuje…“;
//! - [`merat_pri_necinnosti`] – v režime používateľa žiadne meranie pri nečinnosti (skúšobný film, zvuk HDMI).
//!
//! **Obrázok štartu** (H374, `grafika/start/CITAJ.md`): PNG (ISO/IEC 15948) RGB 8 bitov **1920 × 1080**, najviac
//! [`NAJVIAC_BAJTOV_OBRAZKA`]; menšia obrazovka (chladný režim 960 × 540, 1280 × 720) ho dostane zmenšený vlastným
//! kódom (`orchidea_formaty::zmensenie::vmesti`), väčšia zväčšený, iný pomer strán na stred. Miesto pre program (body
//! pri 1080p): riadok textu na stred y = 872 (`#AAC0CC`), pás priebehu y = 932, šírka 560, výška 6 (podklad
//! `#18282C`, priebeh `#9EE6B0`), poznámka y ≈ 992; pás x 660–1260, y 830–960 a spodok obrázka sú tmavé. Obrázok
//! sa dá kedykoľvek vymeniť iným s rovnakým rozložením – stačí nahradiť súbor (prázdny súbor = kvet kódom).

use orchidea_pismo::{Farba, Platno};
use orchidea_vzhlad::Kreslic;
use orchidea_vzhlad::miery::Rez;
use orchidea_vzhlad::tema::{NOC, Tema};
use orchidea_vzhlad::znak::{self, Znak};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

/// **H495:** text, ktorý nakreslil štartér z karty, ostáva bez zmeny až po Domov.
pub mod prevzaty;

/// Obrázok štartu – jediné miesto: `grafika/start/start.png` (prázdny súbor = kvet kreslený kódom).
pub const OBRAZOK: &[u8] = include_bytes!("../../../grafika/start/start.png");
/// Najväčší prijatý súbor obrázka (väčší sa nepoužije – kvet kódom).
pub const NAJVIAC_BAJTOV_OBRAZKA: usize = 4 << 20;
/// Odporúčaný rozmer obrázka.
#[cfg_attr(not(test), allow(dead_code))] // skúšky a výroba predvoleného obrázka
pub const ODPORUCANY_ROZMER: (usize, usize) = (1920, 1080);
/// Štart dlhší ako toto (bez známeho prvého štartu) – upokojujúca poznámka.
pub const DLHY_START: Duration = Duration::from_secs(60);
/// Pomalý úsek hlavnej slučky pred Domovom (riadok `START_FAZA faza=slucka_…`).
pub const POMALY_USEK: Duration = Duration::from_millis(1500);
/// Priečinok a súbor značky prvého štartu na 2. oddiele.
pub const PRIECINOK_ZNACKY: &str = "ORCHIDEA/START";
pub const SUBOR_ZNACKY: &str = "PRVY_START.TXT";

/// Farba pozadia bez obrázka (tmavá) a farby textu a pásu podľa obrázka štartu (H374, „Nočná orchidea“).
const POZADIE: Farba = 0x070C14;
const TEXT: Farba = 0xAAC0CC;
const POZNAMKA: Farba = 0x7F949E;
const PAS_PODKLAD: Farba = 0x18282C;
const PAS_PRIEBEH: Farba = 0x9EE6B0;
const PAS_TEP: Farba = 0xD2F5DA;

/// Text obrazovky štartu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStartu {
    /// bežný štart
    Startuje,
    /// prvý štart nového kľúča (príprava)
    PrvyStart,
    /// štart trvá neobvykle dlho a nevie sa, či je prvý
    Dlhy,
}

/// Text podľa toho, či je štart prvý (`None` = ešte sa nevie) a ako dlho trvá.
pub fn vyber_textu(prvy_start: Option<bool>, trva: Duration) -> TextStartu {
    match prvy_start {
        Some(true) => TextStartu::PrvyStart,
        _ if trva >= DLHY_START => TextStartu::Dlhy,
        _ => TextStartu::Startuje,
    }
}

/// (nadpis, poznámka) v jazyku krabičky (`sk`, `cs`, `en`; iný kód = slovensky).
pub fn texty(t: TextStartu, jazyk: Option<&str>) -> (&'static str, &'static str) {
    let j = match jazyk {
        Some("cs") | Some("cz") => 1,
        Some("en") => 2,
        _ => 0,
    };
    let v: [(&str, &str); 3] = match t {
        TextStartu::Startuje => [
            ("Štartuje…", "Chvíľu strpenia, krabička sa zapína."),
            ("Spouští se…", "Chvilku strpení, krabička se zapíná."),
            ("Starting…", "Please wait, the box is starting."),
        ],
        TextStartu::PrvyStart => [
            (
                "Pripravujem krabičku…",
                "Len pri prvom štarte, môže to trvať niekoľko minút. Krabičku nevypínajte.",
            ),
            (
                "Připravuji krabičku…",
                "Jen při prvním spuštění, může to trvat několik minut. Krabičku nevypínejte.",
            ),
            (
                "Preparing the box…",
                "First start only – this may take a few minutes. Please do not switch it off.",
            ),
        ],
        TextStartu::Dlhy => [
            ("Štartuje…", "Trvá to dlhšie ako zvyčajne. Krabička pracuje – nevypínajte ju."),
            ("Spouští se…", "Trvá to déle než obvykle. Krabička pracuje – nevypínejte ji."),
            (
                "Starting…",
                "This is taking longer than usual. The box is working – please do not switch it off.",
            ),
        ],
    };
    v[j]
}

/// Čo kreslí KLÍČ na obrazovku, ktorú práve drží.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obrazovka {
    /// stavová obrazovka merača (vývojové krabičky – ako doteraz)
    Stav,
    /// obrazovka štartu (logo, text, bodky)
    Start,
    /// nič (obrazovku má Domov, prehrávač alebo hybrid, alebo H67 skrýva stav)
    Nic,
}

/// Vstup rozhodnutia [`vyber_obrazovky`].
#[derive(Debug, Clone, Copy, Default)]
pub struct StavObrazovky {
    /// obraz u používateľa (`rezim=pouzivatel`) na TV krabičke (proces 1, nie skúška v emulátore)
    pub pouzivatel: bool,
    /// TV krabička s Domovom (proces 1, nie skúška)
    pub tv_s_domovom: bool,
    /// H67: Domov sa práve spúšťa (prvá minúta po štarte, Domov ešte nebežal)
    pub domov_sa_spusta: bool,
    /// H67: stavová obrazovka sa má skryť (spúšťa sa alebo beží Domov pri odklade merania)
    pub skryt_stav: bool,
    /// KLÍČ drží obrazovku (inak ju má Domov, prehrávač alebo hybrid, alebo monitor nie je)
    pub drzi_obrazovku: bool,
    /// Domov už raz bežal (obrazovka štartu po jeho konci len v režime používateľa)
    pub domov_bezal: bool,
}

/// **H373:** v režime používateľa sa stavová obrazovka merača neukáže nikdy (ani text na konzole) – namiesto nej
/// obrazovka štartu (aj medzi pádom a novým štartom Domova). Na vývojových krabičkách obrazovka štartu len kým sa
/// spúšťa Domov (predtým čierna); inak ako doteraz (aj stav na konzole bez obrazovky – skúška v emulátore).
pub fn vyber_obrazovky(s: &StavObrazovky) -> Obrazovka {
    if s.pouzivatel {
        if s.drzi_obrazovku { Obrazovka::Start } else { Obrazovka::Nic }
    } else if s.drzi_obrazovku && s.tv_s_domovom && s.domov_sa_spusta && !s.domov_bezal {
        Obrazovka::Start
    } else if s.skryt_stav {
        Obrazovka::Nic
    } else {
        Obrazovka::Stav
    }
}

/// **H373:** meranie pri nečinnosti (H67 – meranie karty, skúšky videa, zvuku HDMI a HEVC, skúšobný film A6) len na
/// vývojových krabičkách. V režime používateľa nie: skúšobný film a skúška zvuku (čierny obraz) by sa rodine ukázali
/// na televízore a výsledok nikto nečíta (zberač je vypnutý).
pub fn merat_pri_necinnosti(pouzivatel: bool) -> bool {
    !pouzivatel
}

/// Fázy štartu od jadra po Domov v poradí (ukazovateľ priebehu – jedna bodka na fázu).
pub const FAZY: [&str; 8] =
    ["jadro", "systemove", "aktualizacia", "nastavenie", "obrazovka", "slucka", "domov_spusteny", "domov"];

/// Riadky `START_FAZA` – každá fáza raz, v čase od štartu jadra (`od_jadra_ms`, uptime) a trvanie od predošlej fázy.
#[derive(Debug, Clone, Default)]
pub struct FazyStartu {
    posledna_ms: u64,
    hotove: Vec<&'static str>,
}

impl FazyStartu {
    /// Fáza `meno` skončila v čase `od_jadra_ms` od štartu jadra. Vráti riadok denníka (raz za fázu).
    pub fn faza(&mut self, meno: &'static str, od_jadra_ms: u64) -> Option<String> {
        if self.hotove.contains(&meno) {
            return None;
        }
        let ms = od_jadra_ms.saturating_sub(self.posledna_ms);
        self.posledna_ms = self.posledna_ms.max(od_jadra_ms);
        self.hotove.push(meno);
        Some(format!("START_FAZA faza={meno} ms={ms} od_jadra_ms={od_jadra_ms} (H373)"))
    }

    /// Koľko fáz z [`FAZY`] je hotových (ukazovateľ priebehu).
    pub fn hotovych(&self) -> usize {
        FAZY.iter().filter(|f| self.hotove.contains(f)).count()
    }

    #[cfg_attr(not(test), allow(dead_code))] // skúšky a výroba predvoleného obrázka
    pub fn je(&self, meno: &str) -> bool {
        self.hotove.contains(&meno)
    }
}

/// **H373:** stopky úsekov jedného kroku hlavnej slučky – kým Domov nenabehol, pomalý úsek (≥ [`POMALY_USEK`]) dá
/// riadok `START_FAZA faza=slucka_<úsek> ms=…`; po Domove nič (stopky sa vypnú).
#[derive(Debug, Clone)]
pub struct StopkyKroku {
    od_ms: u64,
    zapnute: bool,
}

impl StopkyKroku {
    pub fn nove(teraz_ms: u64) -> StopkyKroku {
        StopkyKroku { od_ms: teraz_ms, zapnute: true }
    }

    /// Začiatok kroku slučky.
    pub fn zaciatok(&mut self, teraz_ms: u64) {
        self.od_ms = teraz_ms;
    }

    /// Koniec úseku `usek`; riadok, ak úsek trval dlho.
    pub fn bod(&mut self, usek: &str, teraz_ms: u64) -> Option<String> {
        let ms = teraz_ms.saturating_sub(self.od_ms);
        self.od_ms = teraz_ms;
        (self.zapnute && ms >= POMALY_USEK.as_millis() as u64).then(|| {
            format!("START_FAZA faza=slucka_{usek} ms={ms} od_jadra_ms={teraz_ms} (H373, pomalý úsek)")
        })
    }

    pub fn vypni(&mut self) {
        self.zapnute = false;
    }
}

/// 0 = nevie sa, 1 = prvý štart, 2 = nie prvý.
static PRVY_START: AtomicU8 = AtomicU8::new(0);

/// Výsledok zistenia prvého štartu (vlákno pri štarte).
pub fn nastav_prvy_start(prvy: bool) {
    PRVY_START.store(if prvy { 1 } else { 2 }, Ordering::Relaxed);
}

/// Je to prvý štart kľúča? `None` = ešte sa nevie.
pub fn prvy_start() -> Option<bool> {
    match PRVY_START.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Obsah značky prvého štartu (bez súkromných údajov – len verzia).
pub fn text_znacky(verzia: &str) -> String {
    format!("ORCHIDEA – prvý štart tohto kľúča je za nami (verzia {verzia}). Súbor nemazať (H373).\r\n")
}

/// **H373:** je to prvý štart kľúča `disk` (`sda`, `mmcblk0`)? Na 2. oddiele chýba značka [`SUBOR_ZNACKY`]. Len
/// čítanie (vo vlákne – pripája 2. oddiel). Chyba = nevie sa (text „Štartuje…“).
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn zisti_prvy_start(disk: &str) -> std::io::Result<bool> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk)?;
    if !k.ma_datovy() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "kľúč nemá 2. oddiel"));
    }
    let o = k.otvor_na_datovom_citanie(PRIECINOK_ZNACKY)?;
    Ok(!o.priecinok().join(SUBOR_ZNACKY).exists())
}

/// **H373:** po prvom obraze Domova značka prvého štartu na 2. oddiel (raz – keď už je, nič sa nezapisuje). `true`
/// = zapísaná teraz.
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub fn zapis_znacku(disk: &str, verzia: &str) -> std::io::Result<bool> {
    let k = crate::s3::OddielKarty::spustacieho_disku(disk)?;
    if !k.ma_datovy() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "kľúč nemá 2. oddiel"));
    }
    let o = k.otvor_na_datovom(PRIECINOK_ZNACKY)?;
    if o.priecinok().join(SUBOR_ZNACKY).exists() {
        return Ok(false);
    }
    crate::nastavenia_oddiel::zapis_atomicky(o.priecinok(), SUBOR_ZNACKY, text_znacky(verzia).as_bytes())?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------------------------
// H378 (23. 12. 2026) – plynulý štart bez preblikovania. Vlastník (X96, kľúč 6f5bb183, `rezim=pouzivatel`): „pri
// zmene priebehu vždy preblikla obrazovka, akoby sa nanovo načítal obrázok“. Z kódu [F]: jadro beží v 1080p60
// (`video=` v x96.conf), KLÍČ otváral KMS v chladnom režime (1080p24 – zmena režimu, televízor sa synchronizuje) do
// nového **čierneho** buffra a kreslil až po ukázaní; pri odovzdaní Domovu karta zhasla rovinu (čierna) a Domov
// otvoril KMS v 1080p50 (druhá zmena režimu) opäť do čierneho buffra. Teraz: obrázok do buffra pred ukázaním
// (`Kms::nastav_s`), KLÍČ hneď v režime Domova (`kms::vyber_rezim_startu`), pri odovzdaní obraz ostáva
// (`Kms::zatvor_s_obrazom`) a Domov ukáže ako prvý ten istý obrázok ([`PREMENNA_STARTU`]). Riadky `START_OBRAZ`
// (denník aj čierna skrinka) povedia, koľkokrát sa menil režim a koľko čiernych medzisnímok bolo.
// ---------------------------------------------------------------------------------------------------------------

/// **H378:** premenná prostredia Domova – KLÍČ odovzdal obrazovku s obrazovkou štartu na televízore; Domov ju
/// nakreslí do svojho buffra pred ukázaním (`text=… hotovych=… jazyk=…`).
pub const PREMENNA_STARTU: &str = "KLIC_START_OBRAZ";

fn slovo_textu(t: TextStartu) -> &'static str {
    match t {
        TextStartu::Startuje => "startuje",
        TextStartu::PrvyStart => "prvy",
        TextStartu::Dlhy => "dlhy",
    }
}

/// **H378:** hodnota [`PREMENNA_STARTU`] (bez súkromných údajov – text, počet fáz, kód jazyka). **H495:**
/// `pismo=startera` – na televízore je text štartéra, Domov ho prevezme zo súboru ([`prevzaty`]).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn premenna_startu(text: TextStartu, hotovych: usize, jazyk: Option<&str>) -> String {
    let jazyk = jazyk.filter(|j| !j.is_empty() && j.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or("-");
    let pismo = if prevzaty::odovzdaj() { " pismo=startera" } else { "" };
    format!("text={} hotovych={hotovych} jazyk={jazyk}{pismo}", slovo_textu(text))
}

/// **H378:** obrazovka štartu z [`PREMENNA_STARTU`] (text, hotových fáz, jazyk); `None` = chýba alebo je chybná.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn z_premennej(v: &str) -> Option<(TextStartu, usize, Option<String>)> {
    let pole = |k: &str| v.split_whitespace().find_map(|p| p.strip_prefix(k));
    let text = match pole("text=")? {
        "startuje" => TextStartu::Startuje,
        "prvy" => TextStartu::PrvyStart,
        "dlhy" => TextStartu::Dlhy,
        _ => return None,
    };
    let hotovych = pole("hotovych=")?.parse::<usize>().ok()?.min(FAZY.len());
    let jazyk = pole("jazyk=").filter(|j| *j != "-").map(str::to_string);
    Some((text, hotovych, jazyk))
}

/// **H495:** (Domov) [`z_premennej`] a text štartéra od KLÍČA, ak je na televízore.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn start_od_premennej(v: &str) -> Option<(TextStartu, usize, Option<String>)> {
    if v.split_whitespace().any(|p| p == "pismo=startera") {
        prevzaty::prevezmi();
    }
    z_premennej(v)
}

/// **H378:** riadok `START_OBRAZ krok=<krok> pred=<režim> po=<režim> modeset=ano|nie … predkreslene=ano|nie
/// bez_obrazka_ms=…` – prevzatie obrazu (KLÍČ od jadra, Domov od KLÍČA). `bez_obrazka_ms` = 0, keď bol obrázok
/// v buffri pred ukázaním (inak `-` – kreslil sa až po ukázaní, z čierneho); pri zmene režimu sa televízor znova
/// synchronizuje (čierna 1–3 s – [H], krabička to nezmeria). **H445:** `kreslenie=ŠxVxBb` – snímka, do ktorej sa
/// obrázok kreslil (KLÍČ aj Domov musia mať rovnakú, inak sa obrázok pri prevzatí zmení – rozmazanie).
#[cfg(target_os = "linux")]
pub fn riadok_obrazu(
    krok: &str,
    pred: Option<&crate::kms::Rezim>,
    po: &crate::kms::Rezim,
    nastavenie: Option<crate::kms::NastavenieObrazu>,
    kreslenie: Option<crate::kms::Kreslenie>,
    predkreslene: bool,
    trvanie: Duration,
) -> String {
    let modeset = match nastavenie {
        Some(n) => n.kluce(),
        None => "modeset=? commit_ms=?".into(),
    };
    let tv = if nastavenie.is_some_and(|n| n.modeset.is_some()) { " tv_synchronizacia=ano" } else { "" };
    format!(
        "START_OBRAZ krok={krok} pred={} po={} {modeset}{tv}{} predkreslene={} bez_obrazka_ms={} trvanie_ms={} (H378)",
        pred.map_or("-".to_string(), |r| r.kratko()),
        po.kratko(),
        kreslenie.map_or(String::new(), |k| format!(" kreslenie={}x{}x{}b", k.sirka, k.vyska, k.bitov)),
        if predkreslene { "ano" } else { "nie" },
        if predkreslene { "0" } else { "-" },
        trvanie.as_millis()
    )
}

/// **H459 (vlastník 26. 12. 00:01, 02 X96 po aktualizácii e9692d8):** prevzatie obrazu **štartér → nový KLÍČ**.
/// Po aktualizácii KLÍČ z karty (štartér, R264) nakreslí logo na obrazovku jadra (fbdev), počká na spúšťací nosič
/// a `exec` spustí novú verziu z pamäte – tá je nový proces a doteraz pri čiernej konzole (H236) **vymazala pamäť
/// fbdev** (čierna na televízore) a logo kreslila znova až po dekódovaní obrázka (~0,2–0,5 s čiernej). Tento krok
/// meranie H378 nepoznalo (bez aktualizácie ho niet). `cierna_ms` = `Some(ms)`, keď sa pamäť fbdev s logom
/// štartéra vymazala (čas od vymazania po nové logo), `None` = logo štartéra ostalo, kým ho nové neprekreslilo.
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn riadok_noveho_klica(cierna_ms: Option<u64>, kreslenie_ms: u64) -> String {
    match cierna_ms {
        None => format!(
            "START_OBRAZ krok=novy_klic obraz_startera=ostava predkreslene=ano cierna=nie bez_obrazka_ms=0 \
             kreslenie_ms={kreslenie_ms} (H459)"
        ),
        Some(ms) => format!(
            "START_OBRAZ krok=novy_klic obraz_startera=vymazany predkreslene=nie cierna=ano bez_obrazka_ms={ms} \
             kreslenie_ms={kreslenie_ms} (H459)"
        ),
    }
}

/// **H378:** súhrn prevzatí obrazu od jadra po Domov z riadkov `START_OBRAZ` – koľkokrát sa menil režim (televízor
/// sa synchronizuje) a koľko čiernych medzisnímok (obraz bez obrázka pred ukázaním, čierna pri odovzdaní).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SuhrnObrazu {
    pub prevzati: u32,
    pub zmien_rezimu: u32,
    pub ciernych: u32,
    /// **H445:** koľkokrát sa pri prevzatí zmenila snímka (`kreslenie=ŠxVxBb` – iný rozmer alebo bity → obrázok sa
    /// viditeľne zmení, napr. rozmazaný stredný snímok); 0 = všetky kroky kreslia ten istý obraz bod po bode
    pub zmien_snimky: u32,
    /// posledná snímka (šírka, výška, bity) z riadkov `START_OBRAZ`
    snimka: Option<(u32, u32, u32)>,
}

/// **H445:** `kreslenie=1920x1080x32b` → (1920, 1080, 32).
fn snimka_z_riadku(r: &str) -> Option<(u32, u32, u32)> {
    let v = r.split_whitespace().find_map(|p| p.strip_prefix("kreslenie="))?;
    let mut c = v.strip_suffix('b')?.split('x').map(|x| x.parse::<u32>().ok());
    Some((c.next()??, c.next()??, c.next()??))
}

impl SuhrnObrazu {
    /// Riadok denníka (KLÍČ aj preposlaný od Domova); iné riadky nič nemenia.
    pub fn zapis(&mut self, r: &str) {
        if !r.contains("START_OBRAZ krok=") {
            return;
        }
        let ma = |k: &str| r.split_whitespace().any(|p| p == k);
        if ma("modeset=ano") {
            self.zmien_rezimu += 1;
        }
        if ma("predkreslene=nie") || ma("cierna=ano") {
            self.ciernych += 1;
        }
        if r.contains("predkreslene=") {
            self.prevzati += 1;
        }
        if let Some(n) = snimka_z_riadku(r) {
            if self.snimka.is_some_and(|p| p != n) {
                self.zmien_snimky += 1;
            }
            self.snimka = Some(n);
        }
    }

    /// `START_OBRAZ suhrn prevzati=2 zmien_rezimu=1 ciernych=0 preblikov=1 zmien_snimky=0 (H378)`.
    pub fn riadok(&self) -> String {
        format!(
            "START_OBRAZ suhrn prevzati={} zmien_rezimu={} ciernych={} preblikov={} zmien_snimky={} (H378)",
            self.prevzati,
            self.zmien_rezimu,
            self.ciernych,
            self.zmien_rezimu + self.ciernych,
            self.zmien_snimky
        )
    }
}

/// H378: súhrn tohto štartu (KLÍČ – proces 1).
static SUHRN: std::sync::Mutex<SuhrnObrazu> = std::sync::Mutex::new(SuhrnObrazu {
    prevzati: 0,
    zmien_rezimu: 0,
    ciernych: 0,
    zmien_snimky: 0,
    snimka: None,
});

/// **H378:** riadok denníka do súhrnu štartu (volá `hlas` pri každom riadku `START_OBRAZ krok=…`).
pub fn zaznamenaj(r: &str) {
    SUHRN.lock().unwrap_or_else(|e| e.into_inner()).zapis(r);
}

/// **H378:** súhrn štartu (po prvom obraze Domova).
#[cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]
pub fn suhrn() -> SuhrnObrazu {
    *SUHRN.lock().unwrap_or_else(|e| e.into_inner())
}

/// 8-bitové RGB, RGBA alebo sivá → body 0xRRGGBB (priehľadnosť zložená na čiernu).
fn na_body(o: &orchidea_formaty::Obraz) -> Option<Vec<Farba>> {
    use orchidea_formaty::{Model, Vzorky};
    let Vzorky::U8(v) = &o.vzorky else { return None };
    let k = o.kanaly();
    if k == 0 || o.sirka == 0 || o.vyska == 0 || v.len() != o.sirka * o.vyska * k {
        return None;
    }
    let farebnych = if o.alfa { k - 1 } else { k };
    Some(
        v.chunks_exact(k)
            .map(|p| {
                let a = if o.alfa { p[k - 1] as u32 } else { 255 };
                let (r, g, b) = match (o.model, farebnych) {
                    (Model::Siva, _) | (_, 1) => (p[0], p[0], p[0]),
                    _ => (p[0], p[1], p[2]),
                };
                let s = |c: u8| (c as u32 * a + 127) / 255;
                (s(r) << 16) | (s(g) << 8) | s(b)
            })
            .collect(),
    )
}

/// PNG zo súboru (`None` = prázdny, chybný alebo príliš veľký súbor – kvet kódom).
fn citaj_png(data: &[u8]) -> Option<orchidea_formaty::Obraz> {
    if data.is_empty() || data.len() > NAJVIAC_BAJTOV_OBRAZKA {
        return None;
    }
    let limity = orchidea_formaty::Limity { pixelov: 4096 * 4096, bajtov: 64 << 20, metadat: 1 << 20 };
    orchidea_formaty::png::citaj(data, &limity).ok()
}

/// Obrázok štartu zo súboru PNG ako body 0xRRGGBB v pôvodnom rozmere (skúšky).
#[cfg(test)]
fn obrazok_z_png(data: &[u8]) -> Option<(Vec<Farba>, usize, usize)> {
    let o = citaj_png(data)?;
    Some((na_body(&o)?, o.sirka, o.vyska))
}

/// Obrázok štartu v pamäti: dekódovaný súbor (raz za proces, kým sa neuvoľní) a obrázok pripravený pre jeden
/// rozmer obrazovky (body, šírka, výška) – zmenšený vlastným kódom (`orchidea_formaty::zmensenie::vmesti`) raz za
/// rozmer. **H445:** pri štarte s Domovom majú jadro, KLÍČ aj Domov ten istý rozmer (`kms::poradie_kreslenia`) – jedna
/// príprava, jeden obraz bod po bode (predtým KLÍČ 960 × 540 × 16 b – rozmazaný stredný snímok).
#[derive(Default)]
struct Pamat {
    /// `None` = ešte nečítaný, `Some(None)` = súbor sa nedá použiť
    zdroj: Option<Option<orchidea_formaty::Obraz>>,
    #[allow(clippy::type_complexity)]
    pripraveny: Option<((usize, usize), Option<(Vec<Farba>, usize, usize)>)>,
}

#[cfg(not(test))]
static PAMAT: std::sync::Mutex<Option<Pamat>> = std::sync::Mutex::new(None);

#[cfg(not(test))]
fn pamat<R>(f: impl FnOnce(&mut Option<Pamat>) -> R) -> R {
    f(&mut PAMAT.lock().unwrap_or_else(|e| e.into_inner()))
}

// skúšky bežia súbežne v jednom procese – uvoľnenie v jednej nesmie vziať obrázok druhej (ako `prevzaty`)
#[cfg(test)]
thread_local!(static PAMAT: std::cell::RefCell<Option<Pamat>> = const { std::cell::RefCell::new(None) });

#[cfg(test)]
fn pamat<R>(f: impl FnOnce(&mut Option<Pamat>) -> R) -> R {
    PAMAT.with(|p| f(&mut p.borrow_mut()))
}

/// Obrázok pre obrazovku `w × h`: z pamäte, inak dekódovanie súboru a zmenšenie (raz za rozmer).
fn s_obrazkom<R>(w: usize, h: usize, f: impl FnOnce(Option<(&[Farba], usize, usize)>) -> R) -> R {
    pamat(|g| {
        let p = g.get_or_insert_with(Pamat::default);
        if p.pripraveny.as_ref().is_none_or(|(r, _)| *r != (w, h)) {
            let zdroj = p.zdroj.get_or_insert_with(|| citaj_png(OBRAZOK));
            let o = zdroj.as_ref().and_then(|o| {
                let z;
                let o = if o.sirka > w || o.vyska > h {
                    z = orchidea_formaty::zmensenie::vmesti(o, w, h).ok()?;
                    &z
                } else {
                    o
                };
                Some((na_body(o)?, o.sirka, o.vyska))
            });
            p.pripraveny = Some(((w, h), o));
        }
        f(p.pripraveny.as_ref().and_then(|(_, o)| o.as_ref()).map(|(b, ow, oh)| (b.as_slice(), *ow, *oh)))
    })
}

/// Kreslil sa pri poslednom kreslení obrázok zo súboru (inak kvet kódom)?
pub fn ma_obrazok() -> bool {
    pamat(|p| p.as_ref().and_then(|p| p.pripraveny.as_ref()).is_some_and(|(_, o)| o.is_some()))
}

/// Po štarte Domova: pamäť obrázka (súbor ~6 MB a pripravený obrázok) späť systému – KLÍČ je proces 1 a beží stále.
/// Pri ďalšej obrazovke štartu (pád Domova) sa súbor prečíta znova.
pub fn uvolni() {
    pamat(|p| *p = None);
    prevzaty::uvolni();
}

/// Predvolený obrázok (kvet ORCHIDEE kódom a meno) – `sirka × vyska`, bez textov štartu.
pub fn kresli_predvoleny(k: &mut Kreslic, sirka: f32, vyska: f32, t: &Tema) {
    let s = vyska * 0.36;
    znak::kresli(k, Znak::Orchidea, t, (sirka - s) / 2.0, vyska * 0.14, s);
    let rez = Rez { meno: "start meno", velkost: vyska * 0.065, hrubka: vyska * 0.065 * 0.11 };
    k.text_v_strede("ORCHIDEA", 0.0, sirka, vyska * 0.63, rez, POZNAMKA);
}

/// Obrázok štartu (alebo kvet kódom) na obrazovke `sirka × vyska` – bez textu a pásu priebehu.
fn podklad(sirka: usize, vyska: usize) -> Kreslic {
    let (w, h) = (sirka as f32, vyska as f32);
    let mut k = Kreslic::novy(w, h, 1.0, POZADIE);
    let obrazok = s_obrazkom(sirka, vyska, |o| match o {
        // 1 : 1 – len kópia
        Some((body, ow, oh)) if (ow, oh) == (sirka, vyska) => {
            k.p.body.copy_from_slice(body);
            true
        }
        // iný pomer strán alebo menší obrázok – na stred, celý (okraje tmavé)
        Some((body, ow, oh)) => {
            let m = (w / ow as f32).min(h / oh as f32);
            let (cw, ch) = (ow as f32 * m, oh as f32 * m);
            k.obraz(body, ow, oh, (w - cw) / 2.0, (h - ch) / 2.0, cw, ch, 0.0);
            true
        }
        None => false,
    });
    if !obrazok {
        kresli_predvoleny(&mut k, w, h, &NOC);
    }
    k
}

/// Obrazovka štartu `sirka × vyska`: obrázok (alebo kvet kódom), riadok textu, tenký pás priebehu (`hotovych`
/// z `vsetkych` fáz; `tep` = sekundy – koniec pásu sa raz za 2 s jemne rozjasní) a pod ním poznámka. Rozloženie podľa
/// H374 (body pri 1080p): text na stred y = 872, pás y = 932, šírka 560, výška 6; pod tým tmavé pozadie. **Jediné miesto,
/// kde sa obrazovka štartu kreslí** (obrazovka jadra, KLÍČ, slučka, Domov); H495: text, ktorý je už na obrazovke od
/// štartéra, sa nekreslí znova, len prevezme ([`prevzaty`]).
pub fn nakresli(
    sirka: usize,
    vyska: usize,
    text: TextStartu,
    jazyk: Option<&str>,
    hotovych: usize,
    vsetkych: usize,
    tep: u64,
) -> Platno {
    let (w, h) = (sirka as f32, vyska as f32);
    let mut k = podklad(sirka, vyska);
    let j = h / 1080.0;
    let (nadpis, poznamka) = texty(text, jazyk);
    let [hotovy_nadpis, hotova_poznamka] = prevzaty::vloz(&mut k.p, (nadpis, poznamka));
    let r1 = Rez { meno: "start text", velkost: 34.0 * j, hrubka: 34.0 * j * 0.09 };
    let r2 = Rez { meno: "start poznamka", velkost: 24.0 * j, hrubka: 24.0 * j * 0.08 };
    // stred riadku y = 872 → účiar o ~0,35 výšky písma nižšie
    if !hotovy_nadpis {
        k.text_v_strede(nadpis, 0.0, w, (872.0 + 34.0 * 0.35) * j, r1, TEXT);
    }
    // pás priebehu
    let (pw, ph, py) = (560.0 * j, (6.0 * j).max(2.0), 932.0 * j);
    let px = (w - pw) / 2.0;
    k.obdlznik(px, py, pw, ph, ph / 2.0, PAS_PODKLAD);
    let podiel = (hotovych.min(vsetkych) as f32 / vsetkych.max(1) as f32).clamp(0.0, 1.0);
    let plne = (pw * podiel).max(ph);
    k.obdlznik(px, py, plne, ph, ph / 2.0, PAS_PRIEBEH);
    if hotovych < vsetkych {
        // jemný tep konca pásu (raz za 2 s) – krabička pracuje; nie animácia
        let koniec = (12.0 * j).min(plne);
        let f = if tep.is_multiple_of(2) { PAS_TEP } else { PAS_PRIEBEH };
        k.obdlznik(px + plne - koniec, py, koniec, ph, ph / 2.0, f);
    }
    if !hotova_poznamka {
        k.text_v_strede(poznamka, 0.0, w, 992.0 * j, r2, POZNAMKA);
    }
    k.p
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// H373: text podľa prvého štartu a trvania.
    #[test]
    fn h373_vyber_textu() {
        let s = Duration::from_secs;
        assert_eq!(vyber_textu(None, s(5)), TextStartu::Startuje);
        assert_eq!(vyber_textu(Some(false), s(5)), TextStartu::Startuje);
        assert_eq!(vyber_textu(Some(true), s(5)), TextStartu::PrvyStart);
        assert_eq!(vyber_textu(Some(true), s(300)), TextStartu::PrvyStart);
        assert_eq!(vyber_textu(None, s(61)), TextStartu::Dlhy);
        assert_eq!(vyber_textu(Some(false), s(200)), TextStartu::Dlhy);
        assert_eq!(texty(TextStartu::PrvyStart, Some("sk")).0, "Pripravujem krabičku…");
        assert!(texty(TextStartu::PrvyStart, None).1.contains("Len pri prvom štarte"));
        assert_eq!(texty(TextStartu::Startuje, Some("cs")).0, "Spouští se…");
        assert_eq!(texty(TextStartu::Startuje, Some("en")).0, "Starting…");
        assert_eq!(texty(TextStartu::Dlhy, Some("de")), texty(TextStartu::Dlhy, Some("sk")));
    }

    /// H373: v režime používateľa sa stavová obrazovka merača neukáže nikdy – ani po minúte, ani medzi pádom a novým
    /// štartom Domova, ani keď H67 stav neskrýva.
    #[test]
    fn h373_pouzivatel_bez_obrazovky_merania() {
        for domov_sa_spusta in [false, true] {
            for skryt_stav in [false, true] {
                for domov_bezal in [false, true] {
                    for tv_s_domovom in [false, true] {
                        let s = StavObrazovky {
                            pouzivatel: true,
                            tv_s_domovom,
                            domov_sa_spusta,
                            skryt_stav,
                            drzi_obrazovku: true,
                            domov_bezal,
                        };
                        assert_eq!(vyber_obrazovky(&s), Obrazovka::Start, "{s:?}");
                        let inde = StavObrazovky { drzi_obrazovku: false, ..s };
                        assert_eq!(vyber_obrazovky(&inde), Obrazovka::Nic, "{s:?}");
                    }
                }
            }
        }
    }

    /// H373: v režime používateľa žiadne meranie pri nečinnosti (film A6, zvuk HDMI, meranie karty).
    #[test]
    fn h373_bez_merania_pri_necinnosti_u_pouzivatela() {
        assert!(!merat_pri_necinnosti(true));
        assert!(merat_pri_necinnosti(false));
    }

    /// H373: vývojové krabičky – obrazovka štartu len kým sa spúšťa Domov, inak ako doteraz (stav / skrytý stav).
    #[test]
    fn h373_vyvojova_krabicka_ako_doteraz() {
        let z = StavObrazovky { tv_s_domovom: true, drzi_obrazovku: true, ..Default::default() };
        assert_eq!(
            vyber_obrazovky(&StavObrazovky { domov_sa_spusta: true, skryt_stav: true, ..z }),
            Obrazovka::Start
        );
        assert_eq!(vyber_obrazovky(&StavObrazovky { skryt_stav: true, ..z }), Obrazovka::Nic);
        assert_eq!(vyber_obrazovky(&z), Obrazovka::Stav);
        assert_eq!(
            vyber_obrazovky(&StavObrazovky {
                domov_sa_spusta: true,
                skryt_stav: true,
                domov_bezal: true,
                ..z
            }),
            Obrazovka::Nic
        );
        // krabička bez Domova (meracia) – stavová obrazovka; bez obrazovky stav na konzolu (skúška v emulátore)
        assert_eq!(
            vyber_obrazovky(&StavObrazovky { drzi_obrazovku: true, ..Default::default() }),
            Obrazovka::Stav
        );
        assert_eq!(vyber_obrazovky(&StavObrazovky::default()), Obrazovka::Stav);
        assert_eq!(
            vyber_obrazovky(&StavObrazovky {
                domov_sa_spusta: true,
                skryt_stav: true,
                drzi_obrazovku: false,
                ..z
            }),
            Obrazovka::Nic
        );
    }

    /// H373: fázy štartu – každá raz, trvanie od predošlej, poradie a ukazovateľ priebehu.
    #[test]
    fn h373_poradie_faz() {
        let mut f = FazyStartu::default();
        assert_eq!(f.faza("jadro", 1200).unwrap(), "START_FAZA faza=jadro ms=1200 od_jadra_ms=1200 (H373)");
        assert_eq!(f.faza("jadro", 1300), None, "raz");
        assert_eq!(
            f.faza("systemove", 1290).unwrap(),
            "START_FAZA faza=systemove ms=90 od_jadra_ms=1290 (H373)"
        );
        assert!(f.faza("aktualizacia", 4250).unwrap().contains("ms=2960"));
        assert_eq!(f.hotovych(), 3);
        assert!(f.je("systemove") && !f.je("domov"));
        for (i, m) in FAZY.iter().enumerate().skip(3) {
            assert!(f.faza(m, 5000 + i as u64 * 100).is_some());
        }
        assert_eq!(f.hotovych(), FAZY.len());
        assert_eq!(FAZY.first(), Some(&"jadro"));
        assert_eq!(FAZY.last(), Some(&"domov"));
        // riadky bez súkromných údajov – len meno a čísla
        let r = FazyStartu::default().faza("nastavenie", 9).unwrap();
        assert!(r.split_whitespace().skip(1).all(|p| p.contains('=') || p == "(H373)"), "{r}");
    }

    /// H373: pomalý úsek slučky pred Domovom dá riadok, rýchly nie; po vypnutí nič.
    #[test]
    fn h373_stopky_kroku() {
        let mut s = StopkyKroku::nove(1000);
        assert_eq!(s.bod("strazca", 1200), None);
        assert_eq!(
            s.bod("periferie", 4000).unwrap(),
            "START_FAZA faza=slucka_periferie ms=2800 od_jadra_ms=4000 (H373, pomalý úsek)"
        );
        s.zaciatok(10_000);
        assert!(s.bod("domov", 200_000).is_some());
        s.vypni();
        assert_eq!(s.bod("x", 900_000), None);
    }

    /// H373: obrazovka štartu sa nakreslí v chladnom rozmere aj v 1080p a 720p (obrázok zmenšený vlastným kódom);
    /// tep priebehu mení len pás (prekreslenie raz za sekundu zapíše len pár riadkov) a obrázok v pamäti sa po Domove
    /// uvoľní.
    #[test]
    fn h373_kreslenie_startu() {
        for (w, h) in [(960, 540), (1920, 1080), (1280, 720)] {
            let p = nakresli(w, h, TextStartu::PrvyStart, Some("sk"), 3, FAZY.len(), 0);
            assert_eq!((p.sirka, p.vyska, p.body.len()), (w, h, w * h));
            // niečo okrem pozadia (logo, text)
            assert!(p.body.iter().filter(|&&b| b != POZADIE).count() > w * h / 200, "{w}×{h}");
            assert_eq!(ma_obrazok(), !OBRAZOK.is_empty(), "{w}×{h}");
            // pás priebehu na mieste podľa H374 (y = 932 pri 1080p, na stred): podklad aj priebeh
            let y = (935 * h / 1080).min(h - 1);
            let riadok = &p.body[y * w..(y + 1) * w];
            assert!(riadok.contains(&PAS_PODKLAD) && riadok.contains(&PAS_PRIEBEH), "{w}×{h}");
        }
        let a = nakresli(960, 540, TextStartu::Startuje, None, 3, 8, 0);
        let b = nakresli(960, 540, TextStartu::Startuje, None, 3, 8, 1);
        let zmenene: Vec<usize> =
            (0..540).filter(|&y| a.body[y * 960..(y + 1) * 960] != b.body[y * 960..(y + 1) * 960]).collect();
        assert!(
            !zmenene.is_empty() && zmenene.iter().all(|&y| (460..475).contains(&y)),
            "len pás: {zmenene:?}"
        );
        uvolni();
        assert!(!ma_obrazok());
    }

    /// H378: obrazovka štartu pre Domov (premenná prostredia) – tam a späť, chybné hodnoty nič; bez súkromných údajov.
    #[test]
    fn h378_premenna_startu() {
        let v = premenna_startu(TextStartu::PrvyStart, 7, Some("cs"));
        assert_eq!(v, "text=prvy hotovych=7 jazyk=cs");
        assert_eq!(z_premennej(&v), Some((TextStartu::PrvyStart, 7, Some("cs".into()))));
        let bez = premenna_startu(TextStartu::Startuje, 99, None);
        assert_eq!(z_premennej(&bez), Some((TextStartu::Startuje, FAZY.len(), None)));
        // jazyk len písmená (nič iné sa do prostredia nedostane)
        assert_eq!(premenna_startu(TextStartu::Dlhy, 3, Some("x y")), "text=dlhy hotovych=3 jazyk=-");
        assert_eq!(z_premennej(""), None);
        assert_eq!(z_premennej("text=iny hotovych=1"), None);
        assert_eq!(z_premennej("text=dlhy hotovych=x"), None);
    }

    /// H378: riadky `START_OBRAZ` a súhrn – doterajší štart (dve zmeny režimu, tri čierne medzisnímky) a plynulý štart
    /// (obrázok pred ukázaním, obraz ostáva pri odovzdaní, jedna alebo žiadna zmena režimu).
    #[test]
    #[cfg(target_os = "linux")]
    fn h378_suhrn_preblikov() {
        use crate::kms::{DovodModesetu, NastavenieObrazu, Rezim};
        let r = |hz: f64| Rezim {
            sirka: 1920,
            vyska: 1080,
            obnova: hz,
            takt_khz: 148_500,
            prekladany: false,
            preferovany: false,
        };
        let so = Some(NastavenieObrazu { modeset: Some(DovodModesetu::InyRezim), commit_us: 140_000 });
        let bez = Some(NastavenieObrazu { modeset: None, commit_us: 21_000 });
        let ms = Duration::from_millis;
        let klic = riadok_obrazu("klic_kms", Some(&r(60.0)), &r(50.0), so, None, true, ms(180));
        assert_eq!(
            klic,
            "START_OBRAZ krok=klic_kms pred=1920x1080@60 po=1920x1080@50 modeset=ano dovod=iny_rezim commit_ms=140 \
             tv_synchronizacia=ano predkreslene=ano bez_obrazka_ms=0 trvanie_ms=180 (H378)"
        );
        let domov = riadok_obrazu("domov", Some(&r(50.0)), &r(50.0), bez, None, true, ms(90));
        assert!(
            domov.contains("modeset=nie") && domov.contains("bez_obrazka_ms=0") && !domov.contains("tv_")
        );
        assert!(crate::cierna_skrinka::je_dolezity(&domov), "do čiernej skrinky");
        // plynulý štart s jadrom v 1080p60: jedna zmena režimu (KLÍČ), nijaká čierna
        let mut s = SuhrnObrazu::default();
        s.zapis("START_OBRAZ krok=jadro_fbdev rozmer=1920x1080 kreslenie_ms=40 (H378)");
        s.zapis(&klic);
        s.zapis("START_OBRAZ krok=odovzdanie_domovu obraz_ostava=ano cierna=nie – … (H378)");
        s.zapis(&format!("TV {domov}"));
        s.zapis("START_FAZA faza=domov ms=1 od_jadra_ms=2 (H373)");
        assert_eq!((s.prevzati, s.zmien_rezimu, s.ciernych, s.zmien_snimky), (2, 1, 0, 0));
        assert_eq!(
            s.riadok(),
            "START_OBRAZ suhrn prevzati=2 zmien_rezimu=1 ciernych=0 preblikov=1 zmien_snimky=0 (H378)"
        );
        // doterajší štart: čierny buffer KLÍČA, čierna pri odovzdaní, čierny buffer Domova, dve zmeny režimu
        let mut d = SuhrnObrazu::default();
        d.zapis(&riadok_obrazu("klic_kms", Some(&r(60.0)), &r(24.0), so, None, false, ms(1)));
        d.zapis("START_OBRAZ krok=odovzdanie_domovu obraz_ostava=nie cierna=ano – x (H378)");
        d.zapis(&riadok_obrazu("domov", Some(&r(24.0)), &r(50.0), so, None, false, ms(1)));
        assert_eq!(
            d.riadok(),
            "START_OBRAZ suhrn prevzati=2 zmien_rezimu=2 ciernych=3 preblikov=5 zmien_snimky=0 (H378)"
        );
    }

    /// **H459:** štart po aktualizácii (štartér → nový KLÍČ cez `exec`): logo štartéra vymazané (čierna medzi dvoma
    /// logami – postreh vlastníka 26. 12.) sa v súhrne ráta ako čierna medzisnímka a prebliknutie; logo, ktoré ostalo,
    /// nie.
    #[test]
    #[cfg(target_os = "linux")]
    fn h459_novy_klic_cierna_v_suhrne() {
        let cierna = riadok_noveho_klica(Some(420), 218);
        assert_eq!(
            cierna,
            "START_OBRAZ krok=novy_klic obraz_startera=vymazany predkreslene=nie cierna=ano bez_obrazka_ms=420 \
             kreslenie_ms=218 (H459)"
        );
        assert!(crate::cierna_skrinka::je_dolezity(&cierna), "do čiernej skrinky");
        let ostava = riadok_noveho_klica(None, 218);
        assert!(ostava.contains("cierna=nie") && ostava.contains("bez_obrazka_ms=0"), "{ostava}");
        // štart 26. 12. po aktualizácii (pred opravou): fakty z čiernej skrinky + chýbajúci krok štartéra
        let zvysok = [
            "START_OBRAZ krok=jadro_fbdev rozmer=1920x1080 kreslenie=1920x1080x32b kreslenie_ms=218 (H378)",
            "START_OBRAZ krok=klic_kms pred=1920x1080@60 po=1920x1080@60 modeset=nie commit_ms=20 \
             kreslenie=1920x1080x32b predkreslene=ano bez_obrazka_ms=0 trvanie_ms=300 (H378)",
            "START_OBRAZ krok=odovzdanie_domovu obraz_ostava=ano cierna=nie – … (H378)",
            "TV START_OBRAZ krok=domov pred=1920x1080@60 po=1920x1080@60 modeset=nie commit_ms=20 \
             kreslenie=1920x1080x32b predkreslene=ano bez_obrazka_ms=0 trvanie_ms=601 (H378)",
        ];
        let mut pred = SuhrnObrazu::default();
        pred.zapis(&cierna);
        zvysok.iter().for_each(|r| pred.zapis(r));
        assert_eq!((pred.prevzati, pred.ciernych, pred.zmien_snimky), (3, 1, 0));
        assert!(pred.riadok().contains("ciernych=1 preblikov=1"), "{}", pred.riadok());
        let mut po = SuhrnObrazu::default();
        po.zapis(&ostava);
        zvysok.iter().for_each(|r| po.zapis(r));
        assert_eq!((po.prevzati, po.ciernych), (3, 0));
        assert!(po.riadok().contains("ciernych=0 preblikov=0"), "{}", po.riadok());
    }

    /// **H445:** `kreslenie=` v riadkoch `START_OBRAZ` a súhrn `zmien_snimky` – štart 25. 12. (jadro 1080p × 32 b,
    /// KLÍČ chladne 960 × 540 × 16 b, Domov 1080p × 32 b: dve zmeny snímky – rozmazaný stredný obraz) a po oprave
    /// (všetky tri rovnaké).
    #[test]
    #[cfg(target_os = "linux")]
    fn h445_suhrn_zmien_snimky() {
        use crate::kms::{Kreslenie, NastavenieObrazu, Rezim};
        let r = Rezim {
            sirka: 1920,
            vyska: 1080,
            obnova: 60.0,
            takt_khz: 148_500,
            prekladany: false,
            preferovany: false,
        };
        let bez = Some(NastavenieObrazu { modeset: None, commit_us: 12_000 });
        let ms = Duration::from_millis;
        let plne = Kreslenie { sirka: 1920, vyska: 1080, bitov: 32 };
        let chladne = Kreslenie { sirka: 960, vyska: 540, bitov: 16 };
        let jadro =
            "START_OBRAZ krok=jadro_fbdev rozmer=1920x1080 kreslenie=1920x1080x32b kreslenie_ms=226 (H378)";
        let klic = |k| riadok_obrazu("klic_kms", Some(&r), &r, bez, Some(k), true, ms(12));
        let domov = format!("TV {}", riadok_obrazu("domov", Some(&r), &r, bez, Some(plne), true, ms(30)));
        assert!(klic(chladne).contains(" kreslenie=960x540x16b predkreslene=ano"), "{}", klic(chladne));
        assert!(
            crate::cierna_skrinka::cisti(&domov).contains("kreslenie=1920x1080x32b"),
            "čierna skrinka: {domov}"
        );
        let suhrn = |k| {
            let mut s = SuhrnObrazu::default();
            for x in [jadro.to_string(), klic(k), domov.clone()] {
                s.zapis(&x);
            }
            s
        };
        assert_eq!(suhrn(chladne).zmien_snimky, 2, "pred opravou: jadro → KLÍČ → Domov");
        assert_eq!(suhrn(plne).zmien_snimky, 0, "po oprave: jedna snímka");
        assert!(suhrn(plne).riadok().contains(" zmien_snimky=0 "));
        assert_eq!(snimka_z_riadku("kreslenie=1920x1080x32"), None);
        assert_eq!(snimka_z_riadku("START_OBRAZ krok=jadro_fbdev rozmer=1920x1080 kreslenie_ms=40"), None);
    }

    /// **H445 – tri snímky obrazovky štartu bod po bode.** Obraz jadra (fbdev, `Displej::ukaz` → `FormatBodu::preved`),
    /// KLÍČ (buffer KMS pred Domovom – snímka z `kms::poradie_kreslenia`, `linux::zapis_platno`) a Domov (snímka
    /// rozhrania `nastavenia_tv::rozhranie`, `tv_obrazovka::kresli_start_do`) pri 1920 × 1080, 1280 × 720 a 3840 × 2160
    /// (4K: úsporné rozhranie 1920 × 1080 – zväčší ho obvod obrazu). Všetky tri musia byť rovnaké (KLÍČ a Domov bajt
    /// po bajte, jadro v zložkách RGB – bajt priehľadnosti fbdev obvod obrazu nečíta). Pri inom počte hotových fáz sa
    /// smie líšiť len pás priebehu – obrázok orchidey nikdy.
    #[test]
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn h445_tri_snimky_startu_bod_po_bode() {
        use crate::chlad::Ciel;
        use crate::kms::{Kreslenie, Rezim, XRGB8888, poradie_kreslenia};
        use crate::obrazovka::FormatBodu;
        use orchidea_tv::nastavenia::OstrostRozhrania;
        // fbdev jadra 32 b (A8R8G8B8 – priehľadnosť 8 bitov)
        let fbdev = FormatBodu { bajtov: 4, r: (16, 8), g: (8, 8), b: (0, 8), a: (24, 8) };
        let start = (TextStartu::Startuje, 3, None::<String>);
        for (w, h) in [(1920u16, 1080u16), (1280, 720), (3840, 2160)] {
            let r = Rezim {
                sirka: w,
                vyska: h,
                obnova: 60.0,
                takt_khz: 148_500,
                prekladany: false,
                preferovany: false,
            };
            let domov = crate::nastavenia_tv::rozhranie(&r, OstrostRozhrania::Usporna).kreslenie;
            assert_eq!(domov.bitov, 32);
            assert_eq!(domov.vyska, u32::from(h).min(1080), "{w}×{h}");
            // KLÍČ pred Domovom: snímka Domova pri každom cieli (chladný – predvolený aj v režime používateľa, ostrý,
            // pôvodný); bez obrazovky štartu ostáva chladné kreslenie ako doteraz
            for (ciel, ostre) in [(Ciel::Chladny, false), (Ciel::Chladny, true), (Ciel::Povodny, false)] {
                let p = poradie_kreslenia(&r, ciel, ostre, true);
                assert_eq!(p[0], domov, "{w}×{h} {ciel:?} ostre={ostre}");
                assert!(p.iter().enumerate().all(|(i, k)| !p[..i].contains(k)), "bez opakovaní: {p:?}");
            }
            assert_eq!(poradie_kreslenia(&r, Ciel::Chladny, false, false)[0], Kreslenie::chladne(&r));
            let (sw, sh) = (domov.sirka as usize, domov.vyska as usize);
            let riadok = sw * 4 + 256; // rozostup riadkov KMS väčší ako šírka (zarovnanie ovládača)
            let p = nakresli(sw, sh, start.0, None, start.1, FAZY.len(), 0);
            let mut klic = vec![0u8; riadok * sh];
            assert_eq!(
                crate::linux::zapis_platno(&p, &crate::linux::format_kms(XRGB8888), &mut klic, riadok),
                sh
            );
            let mut dom = vec![0u8; riadok * sh];
            assert!(crate::tv_obrazovka::kresli_start_do(
                &mut dom, riadok, sw as u32, sh as u32, XRGB8888, &start
            ));
            let prvy_rozdiel = klic.iter().zip(&dom).position(|(a, b)| a != b);
            assert_eq!(prvy_rozdiel, None, "{w}×{h}: KLÍČ ≠ Domov");
            let mut fb = Vec::new();
            for y in 0..sh {
                fbdev.preved(&p.body[y * sw..(y + 1) * sw], &mut fb);
                for (x, (j, k)) in fb.chunks_exact(4).zip(dom[y * riadok..].chunks_exact(4)).enumerate() {
                    assert!(j[..3] == k[..3], "{w}×{h}: jadro ≠ Domov v bode {x},{y}");
                }
            }
            // obrázok sa nemení s priebehom – len pás (y = 932 pri 1080p, výška 6, so zaokrúhlením ±2 body)
            let q = nakresli(sw, sh, start.0, None, FAZY.len() - 1, FAZY.len(), 1);
            let j = sh as f32 / 1080.0;
            let (od, po) = (((932.0 - 2.0) * j) as usize, ((932.0 + 6.0 + 2.0) * j).ceil() as usize + 1);
            for (i, (a, b)) in p.body.iter().zip(&q.body).enumerate() {
                assert!(
                    a == b || (od..=po).contains(&(i / sw)),
                    "{w}×{h}: mimo pásu sa zmenil bod {},{}",
                    i % sw,
                    i / sw
                );
            }
            assert_ne!(p.body, q.body, "pás priebehu sa posunul");
        }
    }

    /// H378: mená fáz štartu ostanú v čiernej skrinke (kľúč `faza=`, nie citlivé `meno=`).
    #[test]
    #[cfg(target_os = "linux")]
    fn h378_mena_faz_v_ciernej_skrinke() {
        let r = FazyStartu::default().faza("aktualizacia", 4000).unwrap();
        let p = StopkyKroku::nove(0).bod("strazca_uplatni", 5100).unwrap();
        for x in [r, p] {
            assert!(crate::cierna_skrinka::je_dolezity(&x), "{x}");
            let c = crate::cierna_skrinka::cisti(&x);
            assert!(c.contains("faza=aktualizacia") || c.contains("faza=slucka_strazca_uplatni"), "{c}");
            assert!(!c.contains("skryté"), "{c}");
        }
    }

    /// H373: obrázok štartu – prázdny alebo chybný súbor = kvet kódom; PNG RGB aj RGBA sa prečíta (alfa na čiernu);
    /// vložený `grafika/start/start.png` je použiteľný (H374: 1920 × 1080).
    #[test]
    fn h373_obrazok_png() {
        use orchidea_formaty::obraz::{Model, Obraz, Vzorky};
        assert!(obrazok_z_png(&[]).is_none());
        assert!(obrazok_z_png(b"nie je png").is_none());
        let rgba =
            Obraz::novy(2, 1, Model::Rgb, true, Vzorky::U8(vec![255, 0, 0, 255, 0, 255, 0, 0])).unwrap();
        let png = orchidea_formaty::png::zapis(&rgba, &Default::default()).unwrap();
        let (b, w, h) = obrazok_z_png(&png).unwrap();
        assert_eq!((w, h), (2, 1));
        assert_eq!(b, vec![0xFF0000, 0x000000]);
        let (_, w, h) = obrazok_z_png(OBRAZOK).expect("grafika/start/start.png sa nedá prečítať");
        assert_eq!((w, h), ODPORUCANY_ROZMER);
    }
}
