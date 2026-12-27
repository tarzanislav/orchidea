//! **H470 – tichý reštart do novej verzie v pohotovosti** (vlastník 27. 12. 2026 9:36: „ak je nová aktualizácia
//! a je už stiahnutá a krabička je vypnutá, ale v režime pohotovostnom, aby sa reštartovala sama úplne, tak aby
//! používateľ o tom nevedel, že sa úplne reštartovala a nabehla v novej forme“).
//!
//! Každý reštart do pripravenej verzie (`aktualizacia::restartuj_ak_mozno` – v obraze u používateľa len keď sa
//! nepozerá, `aktualizacie_pouzivatel::smie_restart`; na krabičkách so zberačom po meraní), pri ktorom je **obraz
//! vypnutý** (pohotovosť po „Vypnúť“, obraz vypnutý nečinnosťou alebo spiaci televízor), je **tichý**:
//!
//! 1. **pred reštartom** sa do súboru stavu „pred“ (`aktualizacia/pred.txt` na 1. oddiele kľúča – ten istý zápis ako
//!    H328, žiadny súbor navyše) pridajú riadky [`POLE_TICHY`] a [`POLE_TV`] (ukazoval televízor pred pohotovosťou
//!    krabičku? – pre prebudenie `<Request Active Source>` ako po „Vypnúť“);
//! 2. **po štarte** nová verzia (na skúške) súbor prečíta vo vlákne H328 a značku hneď **zmaže** (súbor sa prepíše bez
//!    nej – ďalší štart tej istej verzie, napr. po páde, už tichý nie je) – [`rozhodnute`];
//! 3. kým značka nie je prečítaná, krabička televízor cez CEC **nezapína** ([`drz_tv`] – žiadne `<Image View On>` ani
//!    `<Active Source>`; do H470 len v obraze u používateľa, H382); po tichom štarte nezapína, kým nepríde človek;
//! 4. automat vypnutia (`vypnutie::Vypnutie::krok`) si značku vezme ([`vezmi_start`]) a krabička je **v pohotovosti
//!    ako po „Vypnúť“** – obraz aj HDMI vypnuté, Domov sa nekreslí na zapnutú obrazovku; riadok
//!    `START_V_POHOTOVOSTI dovod=aktualizacia`. Prebudenie ovládačom alebo televízorom je bežné a ukáže Domov už
//!    v novej verzii. Keď človek stlačil kláves skôr, ako sa značka prečítala, pohotovosť sa nezačne.
//!
//! **H482 (audit Fable aktualizácie H):**
//!
//! - **druh tichého štartu** ([`Druh`], pole [`POLE_DRUH`]): po „Vypnúť“ pohotovosť ako doteraz; po obraze vypnutom
//!   nečinnosťou alebo spiacim televízorom len **vypnutý obraz** (ako Domov → Vypnúť – Hýfa a jej automaty pokračujú
//!   ako pred reštartom). Súbor bez poľa `druh` (zapísaný verziou pred H482) = pohotovosť ako doteraz;
//! - **značka sa drží do potvrdenia verzie** (zmaže ju až potvrdenie – `aktualizacia::potvrd`): každý štart skúšanej
//!   verzie je tichý; **po návrate na predošlú verziu** (skúšaná nebola zdravá) si štart značku prečíta tiež (súbor
//!   patrí inej verzii, než beží) a zmaže ju – televízor sa nezapne ani vtedy. Kým sa značka nečíta, televízor sa
//!   nezapína ani pri bežnom štarte (najviac [`CAKANIE_BEZ_SKUSKY`]);
//! - **posudok zdravia** ([`tichy_pre_posudok`]) pri tichom štarte Domov vyžaduje bez podmienky HDMI a obrazu (proces
//!   Domova beží aj v pohotovosti); keď tichý štart zruší človek ([`zrus`]), ako pri bežnom štarte.
//!
//! **Čo sa takto nedá:** logo pri štarte kreslí ešte štartér – KLÍČ z karty, ktorý aktualizácia nikdy nemení – skôr, ako
//! je kľúč pripojený; obraz jadra (fbdev) tak svieti pár sekúnd, kým ho nevypne pohotovosť. Televízor je v tej chvíli
//! v pohotovosti (poslal ho tam „Vypnúť“) alebo ukazuje iný vstup a krabička mu nič nepošle – obraz jadra ho nezobudí.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// Pole súboru „pred“: `tichy=1` – reštart prišiel pri vypnutom obraze.
pub const POLE_TICHY: &str = "tichy";
/// Pole súboru „pred“: `tv=1` – televízor pred pohotovosťou ukazoval krabičku.
pub const POLE_TV: &str = "tv";
/// **H482:** pole súboru „pred“: `druh=pohotovost` (po „Vypnúť“) alebo `druh=obraz` (nečinnosť, spiaci televízor).
pub const POLE_DRUH: &str = "druh";
/// **H482:** pri štarte bez skúšanej verzie (možný návrat na predošlú verziu) televízor čaká na prečítanie značky
/// najviac toľko (súbor sa číta do sekundy po nastavení; krabička bez nastavenia ho nečíta nikdy).
pub const CAKANIE_BEZ_SKUSKY: Duration = Duration::from_secs(15);

/// **H482:** druh tichého štartu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// pred reštartom bola pohotovosť po „Vypnúť“ – po štarte pohotovosť
    Pohotovost,
    /// pred reštartom bol obraz vypnutý nečinnosťou alebo spiacim televízorom – po štarte len vypnutý obraz
    Obraz,
}

impl Druh {
    pub fn slovo(self) -> &'static str {
        match self {
            Druh::Pohotovost => "pohotovost",
            Druh::Obraz => "obraz",
        }
    }
}

/// **H482:** značka tichého štartu: ukazoval televízor krabičku (`tv`) a druh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Znacka {
    pub tv: bool,
    pub druh: Druh,
}
/// Najdlhšie čakanie na rozhodnutie o tichom štarte – potom (napr. krabička bez nastavenia, súbor sa nečíta nikdy)
/// sa televízor správa ako doteraz.
pub const NAJDLHSIE_CAKANIE: Duration = Duration::from_secs(60);

/// Obraz je práve vypnutý (hlási hlavná slučka cez `aktualizacia_pouzivatel::stav` v oboch režimoch).
static OBRAZ_VYPNUTY: AtomicBool = AtomicBool::new(false);
/// Pohotovosť automatu vypnutia: 0 = nie, 1 = áno (televízor neukazoval krabičku), 2 = áno (ukazoval).
static POHOTOVOST: AtomicU8 = AtomicU8::new(0);
/// Značka zo súboru „pred“ je prečítaná (aj keď nebola).
static ROZHODNUTE: AtomicBool = AtomicBool::new(false);
/// Tento štart je tichý (zostáva aj po [`vezmi_start`]).
static TICHY: AtomicBool = AtomicBool::new(false);
/// **H482:** tichý štart zrušil človek (stlačil kláves skôr, ako sa začal) – posudok zdravia ako pri bežnom štarte.
static ZRUSENY: AtomicBool = AtomicBool::new(false);
/// Pohotovosť (alebo vypnutý obraz) po tichom štarte čaká na automat vypnutia; berie sa raz.
static START: Mutex<Option<Znacka>> = Mutex::new(None);
/// Kedy sa prvý raz pýtala hlavná slučka ([`NAJDLHSIE_CAKANIE`]).
static PRVA_OTAZKA: Mutex<Option<Instant>> = Mutex::new(None);

/// Hlavná slučka: je obraz vypnutý (pohotovosť, nečinnosť, spiaci televízor)?
pub fn hlas_obraz(vypnuty: bool) {
    OBRAZ_VYPNUTY.store(vypnuty, Ordering::Relaxed);
}

/// Automat vypnutia: `Some(tv_ukazoval)` = krabička je v pohotovosti, `None` = nie.
pub fn hlas_pohotovost(p: Option<bool>) {
    POHOTOVOST.store(
        match p {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Ordering::Relaxed,
    );
}

/// Je automat vypnutia v pohotovosti („Vypnúť“)? – dôvod zápisu `vypnutie` (H470).
pub fn v_pohotovosti() -> bool {
    POHOTOVOST.load(Ordering::Relaxed) != 0
}

/// **H482:** posudok zdravia skúšanej verzie podľa pravidiel tichého štartu (Domov sa vyžaduje bez podmienky HDMI
/// a obrazu)? Tichý štart, ktorý človek nezrušil ([`zrus`]).
pub fn tichy_pre_posudok() -> bool {
    tichy_pre_posudok_z(TICHY.load(Ordering::Relaxed), ZRUSENY.load(Ordering::Relaxed))
}

/// [`tichy_pre_posudok`] zo stavu (čistá logika).
pub fn tichy_pre_posudok_z(tichy: bool, zruseny: bool) -> bool {
    tichy && !zruseny
}

/// **H482:** človek tichý štart zrušil (kláves skôr, ako sa začal) – posudok zdravia ako pri bežnom štarte.
pub fn zrus() {
    ZRUSENY.store(true, Ordering::Relaxed);
}

/// **Pred reštartom do novej verzie:** bude štart tichý? `Some(znacka)` = áno (obraz je vypnutý), `None` = nie.
pub fn pred_restartom() -> Option<Znacka> {
    tichy_z(POHOTOVOST.load(Ordering::Relaxed), OBRAZ_VYPNUTY.load(Ordering::Relaxed))
}

/// [`pred_restartom`] zo stavu (čistá logika): pohotovosť (0/1/2 ako [`POHOTOVOST`]) má prednosť – pozná, či
/// televízor ukazoval krabičku; obraz vypnutý nečinnosťou alebo spiacim televízorom je tichý tiež (televízor sa po
/// štarte neprebudí na `<Request Active Source>`, len na ovládač, výber vstupu či tlačidlo televízora) – **H482:**
/// druh [`Druh::Obraz`] (po štarte len vypnutý obraz, nie pohotovosť).
pub fn tichy_z(pohotovost: u8, obraz_vypnuty: bool) -> Option<Znacka> {
    match pohotovost {
        1 => Some(Znacka { tv: false, druh: Druh::Pohotovost }),
        2 => Some(Znacka { tv: true, druh: Druh::Pohotovost }),
        _ => obraz_vypnuty.then_some(Znacka { tv: false, druh: Druh::Obraz }),
    }
}

/// Riadky značky do súboru „pred“ (prázdne, keď štart nemá byť tichý).
pub fn riadky_znacky(tichy: Option<Znacka>) -> String {
    match tichy {
        Some(z) => format!("{POLE_TICHY}=1\n{POLE_TV}={}\n{POLE_DRUH}={}\n", u8::from(z.tv), z.druh.slovo()),
        None => String::new(),
    }
}

/// Značka zo súboru „pred“: `Some(znacka)` = tichý štart. **H482:** súbor bez poľa `druh` (verzia pred H482) – po
/// „Vypnúť“ ako doteraz ([`Druh::Pohotovost`]).
pub fn znacka_z_textu(t: &str) -> Option<Znacka> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    (pole(POLE_TICHY) == Some("1")).then(|| Znacka {
        tv: pole(POLE_TV) == Some("1"),
        druh: if pole(POLE_DRUH) == Some(Druh::Obraz.slovo()) { Druh::Obraz } else { Druh::Pohotovost },
    })
}

/// Súbor „pred“ bez značky (**H482:** zmaže ju potvrdenie verzie alebo štart po návrate na predošlú verziu).
pub fn bez_znacky(t: &str) -> String {
    t.lines()
        .filter(|r| {
            let k = r.trim().split('=').next().unwrap_or("");
            k != POLE_TICHY && k != POLE_TV && k != POLE_DRUH
        })
        .map(|r| format!("{r}\n"))
        .collect()
}

/// **Po štarte:** značka je prečítaná (`tichy` – `Some(znacka)` = tichý štart). Rozhoduje prvé volanie; vráti
/// riadok denníka `START_V_POHOTOVOSTI`, keď je štart tichý.
pub fn rozhodnute(tichy: Option<Znacka>) -> Option<String> {
    if ROZHODNUTE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let z = tichy?;
    TICHY.store(true, Ordering::SeqCst);
    *crate::posledna_sanca::zamkni(&START) = Some(z);
    Some(format!(
        "START_V_POHOTOVOSTI dovod=aktualizacia tv_ukazoval_krabicku={} druh={} – televízor sa nezapína, {} \
         (H470, H482)",
        if z.tv { "ano" } else { "nie" },
        z.druh.slovo(),
        match z.druh {
            Druh::Pohotovost => "krabička ostane v pohotovosti ako po „Vypnúť“",
            Druh::Obraz => "obraz ostane vypnutý ako pred reštartom",
        }
    ))
}

/// Automat vypnutia si vezme tichý štart (raz): `Some(znacka)` = začať pohotovosť alebo vypnúť obraz.
pub fn vezmi_start() -> Option<Znacka> {
    crate::posledna_sanca::zamkni(&START).take()
}

/// **Krok obrazu hlavnej slučky:** nezapínať televízor cez CEC (spolu s `!clovek_bol` volajúceho)? `dlhy` – dlhý
/// test hardvéru (R184, zapne len pre človeka), `po_aktualizacii` = verzia na skúške, `pouzivatel` = obraz
/// u používateľa (`None` – nastavenie ešte nie je: ako obraz u používateľa).
pub fn drz_tv(dlhy: bool, po_aktualizacii: bool, pouzivatel: Option<bool>) -> bool {
    let od = crate::posledna_sanca::zamkni(&PRVA_OTAZKA).get_or_insert_with(Instant::now).elapsed();
    // H482: aj štart bez skúšanej verzie čaká na značku (návrat na predošlú verziu po tichom reštarte) – kratšie
    let lehota = if po_aktualizacii { NAJDLHSIE_CAKANIE } else { CAKANIE_BEZ_SKUSKY };
    dlhy || drz_tv_z(
        po_aktualizacii,
        pouzivatel.unwrap_or(true),
        ROZHODNUTE.load(Ordering::SeqCst) || od >= lehota,
        TICHY.load(Ordering::SeqCst),
    )
}

/// [`drz_tv`] zo stavu (čistá logika): tichý štart vždy; kým sa značka nečíta (po aktualizácii nanajvýš
/// [`NAJDLHSIE_CAKANIE`], **H482:** inak – možný návrat na predošlú verziu – nanajvýš [`CAKANIE_BEZ_SKUSKY`]);
/// v obraze u používateľa po aktualizácii vždy (H382 – televízor zapne až človek).
pub fn drz_tv_z(po_aktualizacii: bool, pouzivatel: bool, rozhodnute: bool, tichy: bool) -> bool {
    tichy || !rozhodnute || (po_aktualizacii && pouzivatel)
}

/// **H482 – značka po štarte (čistá logika):** `skusana` – verzia na skúške (`None` – beží potvrdená verzia alebo
/// KLÍČ z karty), `bezi` – bežiaca potvrdená verzia (`None` pri KLÍČI z karty), `verzia_suboru` – pole `verzia=`
/// súboru „pred“ (pre ktorú verziu bol zapísaný), `znacka` – značka v ňom. Vráti (tichý štart, zmazať značku):
/// skúšaná verzia so svojou značkou – tichý, značka ostáva (zmaže ju potvrdenie); štart inej verzie, než pre ktorú
/// bol súbor zapísaný (návrat na predošlú verziu) – tichý a značka sa zmaže; inak nie.
pub fn po_starte(
    skusana: Option<&str>,
    bezi: Option<&str>,
    verzia_suboru: Option<&str>,
    znacka: Option<Znacka>,
) -> (Option<Znacka>, bool) {
    let Some(z) = znacka else { return (None, false) };
    match skusana {
        Some(v) if verzia_suboru == Some(v) => (Some(z), false),
        Some(_) => (None, false),
        None if verzia_suboru.is_some() && verzia_suboru != bezi => (Some(z), true),
        None => (None, true),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Tichý je reštart pri vypnutom obraze – pohotovosť pozná, či televízor ukazoval krabičku; pri zapnutom
    /// obraze (napr. noc 3–5 h so šetričom) nie.
    #[test]
    fn h470_kedy_je_restart_tichy() {
        let p = |tv| Some(Znacka { tv, druh: Druh::Pohotovost });
        assert_eq!(tichy_z(0, false), None, "obraz svieti – bežný štart");
        assert_eq!(
            tichy_z(0, true),
            Some(Znacka { tv: false, druh: Druh::Obraz }),
            "obraz vypnutý nečinnosťou"
        );
        assert_eq!(tichy_z(1, true), p(false), "pohotovosť, televízor ukazoval iný vstup");
        assert_eq!(tichy_z(2, true), p(true), "pohotovosť, televízor ukazoval krabičku");
        assert_eq!(tichy_z(2, false), p(true), "pohotovosť má prednosť");
    }

    /// **H482:** druh v súbore „pred“ – po „Vypnúť“ pohotovosť, po nečinnosti len obraz; súbor verzie pred H482 (bez
    /// poľa `druh`) sa číta ako pohotovosť (ako doteraz); značka sa maže celá.
    #[test]
    fn h482_druh_znacky_a_stary_format() {
        let pred = "# ORCHIDEA OS – stav pred reštartom\nverzia=abc1234\ndomov=1\n";
        for z in [
            Znacka { tv: false, druh: Druh::Obraz },
            Znacka { tv: true, druh: Druh::Pohotovost },
            Znacka { tv: false, druh: Druh::Pohotovost },
        ] {
            let t = format!("{pred}{}", riadky_znacky(Some(z)));
            assert_eq!(znacka_z_textu(&t), Some(z), "{t}");
            assert_eq!(bez_znacky(&t), pred);
        }
        // starý formát (H470): tichy=1, tv=… bez druhu
        let stary = format!("{pred}tichy=1\ntv=1\n");
        assert_eq!(znacka_z_textu(&stary), Some(Znacka { tv: true, druh: Druh::Pohotovost }));
        assert_eq!(bez_znacky(&stary), pred);
        assert_eq!(
            znacka_z_textu(&format!("{pred}tichy=1\ntv=0\ndruh=nieco\n")).map(|z| z.druh),
            Some(Druh::Pohotovost),
            "neznámy druh – ako doteraz"
        );
    }

    /// **H482 (audit Fable):** značka sa drží do potvrdenia (každý štart skúšanej verzie je tichý) a platí aj pri štarte
    /// po návrate na predošlú verziu (vtedy sa zmaže); bežný štart potvrdenej verzie tichý nie je.
    #[test]
    fn h482_znacka_do_potvrdenia_a_po_navrate() {
        let z = Some(Znacka { tv: false, druh: Druh::Pohotovost });
        // skúšaná verzia new1 so svojou značkou – tichá, značka ostáva (aj po páde a ďalšom pokuse)
        assert_eq!(po_starte(Some("new1"), None, Some("new1"), z), (z, false));
        // súbor inej verzie – skúšaná verzia ho nečíta
        assert_eq!(po_starte(Some("new2"), None, Some("new1"), z), (None, false));
        // návrat: beží potvrdená old0, súbor patrí new1 – tichý štart, značka preč
        assert_eq!(po_starte(None, Some("old0"), Some("new1"), z), (z, true));
        // návrat na KLÍČ z karty
        assert_eq!(po_starte(None, None, Some("new1"), z), (z, true));
        // potvrdená verzia so značkou pre seba (potvrdenie ju nestihlo zmazať) – bežný štart, zmaže ju
        assert_eq!(po_starte(None, Some("new1"), Some("new1"), z), (None, true));
        // bez značky nič
        assert_eq!(po_starte(None, Some("old0"), Some("new1"), None), (None, false));
        // posudok: tichý štart, ktorý človek zrušil – ako bežný
        assert!(tichy_pre_posudok_z(true, false));
        assert!(!tichy_pre_posudok_z(true, true));
        assert!(!tichy_pre_posudok_z(false, false));
    }

    /// Značka v súbore „pred“: zapíše sa, prečíta a zmaže (zvyšok súboru – verzia a Domov pre posudok zdravia –
    /// ostane); súbor bez značky (aj starší) nie je tichý.
    #[test]
    fn h470_znacka_v_subore_pred() {
        let pred = "# ORCHIDEA OS – stav pred reštartom\nverzia=abc1234\ndomov=1\n";
        for tv in [false, true] {
            let z = Znacka { tv, druh: Druh::Pohotovost };
            let t = format!("{pred}{}", riadky_znacky(Some(z)));
            assert_eq!(znacka_z_textu(&t), Some(z));
            let bez = bez_znacky(&t);
            assert_eq!(bez, pred, "značka preč, zvyšok ostáva");
            assert_eq!(znacka_z_textu(&bez), None, "druhý štart už tichý nie je");
        }
        assert_eq!(riadky_znacky(None), "");
        assert_eq!(znacka_z_textu(pred), None);
        assert_eq!(znacka_z_textu("tichy=0\ntv=1\n"), None);
        assert_eq!(znacka_z_textu(" tichy = 1\n"), None, "len presný tvar");
    }

    /// **Po štarte žiadne zapnutie televízora:** tichý štart drží televízor vždy (aj krabička vlastníka so zberačom);
    /// po aktualizácii, kým značka nie je prečítaná; obraz u používateľa po aktualizácii ako H382; bežný štart
    /// (bez aktualizácie) televízor zapína ako doteraz.
    #[test]
    fn h470_po_tichom_starte_bez_cec() {
        // (po_aktualizacii, pouzivatel, rozhodnute, tichy) → drž
        assert!(drz_tv_z(true, false, true, true), "tichý štart, krabička so zberačom");
        assert!(drz_tv_z(true, true, true, true), "tichý štart, obraz u používateľa");
        assert!(drz_tv_z(true, false, false, false), "značka sa ešte číta");
        assert!(!drz_tv_z(true, false, true, false), "so zberačom po aktualizácii bez značky – ako doteraz");
        assert!(drz_tv_z(true, true, true, false), "H382: obraz u používateľa po aktualizácii");
        assert!(!drz_tv_z(false, true, true, false), "bežný štart po prečítaní značky");
        assert!(!drz_tv_z(false, false, true, false));
        // H482: štart po návrate na predošlú verziu (nie na skúške) – kým sa značka nečíta, drží; po tichom áno
        assert!(drz_tv_z(false, false, false, false), "H482: značka sa ešte číta (možný návrat)");
        assert!(drz_tv_z(false, false, true, true), "H482: tichý štart po návrate");
        assert!(CAKANIE_BEZ_SKUSKY < NAJDLHSIE_CAKANIE);
    }
}
