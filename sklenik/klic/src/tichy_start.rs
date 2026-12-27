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
/// Pohotovosť po tichom štarte čaká na automat vypnutia: `Some(tv_ukazoval)`; berie sa raz.
static START: Mutex<Option<bool>> = Mutex::new(None);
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

/// Je tento štart tichý (nová verzia nabehla rovno do pohotovosti)? – posudok zdravia potom Domov nevyžaduje.
pub fn tichy() -> bool {
    TICHY.load(Ordering::Relaxed)
}

/// **Pred reštartom do novej verzie:** bude štart tichý? `Some(tv_ukazoval)` = áno (obraz je vypnutý), `None` = nie.
pub fn pred_restartom() -> Option<bool> {
    tichy_z(POHOTOVOST.load(Ordering::Relaxed), OBRAZ_VYPNUTY.load(Ordering::Relaxed))
}

/// [`pred_restartom`] zo stavu (čistá logika): pohotovosť (0/1/2 ako [`POHOTOVOST`]) má prednosť – pozná, či
/// televízor ukazoval krabičku; obraz vypnutý nečinnosťou alebo spiacim televízorom je tichý tiež (televízor sa po
/// štarte neprebudí na `<Request Active Source>`, len na ovládač, výber vstupu či tlačidlo televízora).
pub fn tichy_z(pohotovost: u8, obraz_vypnuty: bool) -> Option<bool> {
    match pohotovost {
        1 => Some(false),
        2 => Some(true),
        _ => obraz_vypnuty.then_some(false),
    }
}

/// Riadky značky do súboru „pred“ (prázdne, keď štart nemá byť tichý).
pub fn riadky_znacky(tichy: Option<bool>) -> String {
    match tichy {
        Some(tv) => format!("{POLE_TICHY}=1\n{POLE_TV}={}\n", u8::from(tv)),
        None => String::new(),
    }
}

/// Značka zo súboru „pred“: `Some(tv_ukazoval)` = tichý štart.
pub fn znacka_z_textu(t: &str) -> Option<bool> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    (pole(POLE_TICHY) == Some("1")).then(|| pole(POLE_TV) == Some("1"))
}

/// Súbor „pred“ bez značky (po prečítaní sa značka maže – ďalší štart tej istej verzie už tichý nie je).
pub fn bez_znacky(t: &str) -> String {
    t.lines()
        .filter(|r| {
            let k = r.trim().split('=').next().unwrap_or("");
            k != POLE_TICHY && k != POLE_TV
        })
        .map(|r| format!("{r}\n"))
        .collect()
}

/// **Po štarte:** značka je prečítaná (`tichy` – `Some(tv_ukazoval)` = tichý štart). Rozhoduje prvé volanie; vráti
/// riadok denníka `START_V_POHOTOVOSTI`, keď je štart tichý.
pub fn rozhodnute(tichy: Option<bool>) -> Option<String> {
    if ROZHODNUTE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let tv = tichy?;
    TICHY.store(true, Ordering::SeqCst);
    *crate::posledna_sanca::zamkni(&START) = Some(tv);
    Some(format!(
        "START_V_POHOTOVOSTI dovod=aktualizacia tv_ukazoval_krabicku={} – televízor sa nezapína, krabička ostane \
         v pohotovosti ako po „Vypnúť“ (H470)",
        if tv { "ano" } else { "nie" }
    ))
}

/// Automat vypnutia si vezme tichý štart (raz): `Some(tv_ukazoval)` = začať pohotovosť.
pub fn vezmi_start() -> Option<bool> {
    crate::posledna_sanca::zamkni(&START).take()
}

/// **Krok obrazu hlavnej slučky:** nezapínať televízor cez CEC (spolu s `!clovek_bol` volajúceho)? `dlhy` – dlhý
/// test hardvéru (R184, zapne len pre človeka), `po_aktualizacii` = verzia na skúške, `pouzivatel` = obraz
/// u používateľa (`None` – nastavenie ešte nie je: ako obraz u používateľa).
pub fn drz_tv(dlhy: bool, po_aktualizacii: bool, pouzivatel: Option<bool>) -> bool {
    let caka = crate::posledna_sanca::zamkni(&PRVA_OTAZKA).get_or_insert_with(Instant::now).elapsed()
        < NAJDLHSIE_CAKANIE;
    dlhy || drz_tv_z(
        po_aktualizacii,
        pouzivatel.unwrap_or(true),
        ROZHODNUTE.load(Ordering::SeqCst) || !caka,
        TICHY.load(Ordering::SeqCst),
    )
}

/// [`drz_tv`] zo stavu (čistá logika): tichý štart vždy; po aktualizácii, kým sa značka nečíta (nanajvýš
/// [`NAJDLHSIE_CAKANIE`]); v obraze u používateľa po aktualizácii vždy (H382 – televízor zapne až človek).
pub fn drz_tv_z(po_aktualizacii: bool, pouzivatel: bool, rozhodnute: bool, tichy: bool) -> bool {
    tichy || (po_aktualizacii && (!rozhodnute || pouzivatel))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Tichý je reštart pri vypnutom obraze – pohotovosť pozná, či televízor ukazoval krabičku; pri zapnutom
    /// obraze (napr. noc 3–5 h so šetričom) nie.
    #[test]
    fn h470_kedy_je_restart_tichy() {
        assert_eq!(tichy_z(0, false), None, "obraz svieti – bežný štart");
        assert_eq!(tichy_z(0, true), Some(false), "obraz vypnutý nečinnosťou");
        assert_eq!(tichy_z(1, true), Some(false), "pohotovosť, televízor ukazoval iný vstup");
        assert_eq!(tichy_z(2, true), Some(true), "pohotovosť, televízor ukazoval krabičku");
        assert_eq!(tichy_z(2, false), Some(true), "pohotovosť má prednosť");
    }

    /// Značka v súbore „pred“: zapíše sa, prečíta a zmaže (zvyšok súboru – verzia a Domov pre posudok zdravia –
    /// ostane); súbor bez značky (aj starší) nie je tichý.
    #[test]
    fn h470_znacka_v_subore_pred() {
        let pred = "# ORCHIDEA OS – stav pred reštartom\nverzia=abc1234\ndomov=1\n";
        for tv in [false, true] {
            let t = format!("{pred}{}", riadky_znacky(Some(tv)));
            assert_eq!(znacka_z_textu(&t), Some(tv));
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
        assert!(!drz_tv_z(false, true, false, false), "bežný štart");
        assert!(!drz_tv_z(false, false, true, false));
    }
}
