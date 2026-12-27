//! **H470 – aktualizácie hneď** (vlastník 27. 12. 2026 9:33–9:37, doslova: „treba tam doplniť tlačidlo nainštalovať,
//! a nie čakať ako čakateľ na dôchodok“; „ak je update, nech to skontroluje hneď pri štartovaní a hneď nech to sťahuje
//! v pozadí, keď to stiahne, pri najbližšom reštarte nech to nainštaluje rovno“; „treba to urobiť absolútne
//! automatickým tak, že ak je nová aktualizácia, aby sa chyba opravila čím skôr, alebo aby nové funkcionality boli čím
//! skôr“).
//!
//! Politika (čisté funkcie so skúškami – vlákno kanála [`super::spusti`] ich len volá):
//!
//! 1. **Kedy kontrolovať** ([`prva_kontrola`]): hneď, ako má krabička čas zo siete (sieť je hore, overenie
//!    certifikátu má platný čas); keď čas nepríde, najneskôr [`super::PRVA_KONTROLA_PO`] (10 min) ako doteraz. Potom
//!    raz za 24 h. Vždy len mimo filmu a pod prahom tepla (H356).
//! 2. **Kedy sťahovať:** hneď, keď je novšia verzia – v okne zápisu rovno na kľúč (cesta R264 ako doteraz), mimo
//!    neho **do pamäte RAM** (`aktualizacia::stiahni_do_pamate`; overenie podpisu a BLAKE3 je to isté).
//! 3. **Kedy zapisovať na kľúč** ([`dovod_zapisu`]) – 1. oddiel kľúča je zavádzací, výpadok prúdu pri zápise je
//!    riziko, preto len v bezpečnej chvíli: okno H356 (10 min po vypnutí obrazu – **aj po „Vypnúť“**, nie hneď po
//!    ňom: človek, ktorý vypína aj predlžovačku, ju vypne v prvých sekundách; noc 3–5 h; na druhý deň čakania
//!    kedykoľvek mimo filmu – `OKNO_DNI` = 2) a navyše **„Reštartovať“** z ponuky ([`zapis_pred_restartom`] – človek
//!    je pri krabičke, reštart chce) a **„Nainštalovať teraz“** ([`ziadost_instalacie`]).
//! 4. **Kedy reštartovať:** ako doteraz `smie_restart` (bez filmu, 10 min bez klávesu, obraz vypnutý alebo noc);
//!    pri vypnutom obraze je reštart **tichý** ([`crate::tichy_start`]). Zapísaná verzia prežije každý reštart –
//!    štartér ju spustí na skúšku (potvrdenie posudkom zdravia + 15 min, inak návrat na potvrdenú).
//!
//! **Kde sa drží stiahnutá verzia (rozhodnutie):** v pamäti RAM, nie ako kópia na 2. oddiele. Kópia by bola druhý zápis
//! desiatok MB pri každej verzii (opotrebenie kľúča, čas, teplo) a 2. oddiel nesie čiernu skrinku a médiá. Stratí sa
//! len pri vypnutí prúdu pred prvou bezpečnou chvíľou – po štarte sa verzia hneď znova stiahne (minúta siete); verzia
//! zapísaná na 1. oddiel už reštart prežije sama (stav karty, štartér). Stav pre obrazovku – súbor [`SUBOR_STAVU`]
//! v `/run` (pamäť, nie vnútorná pamäť X96).
//!
//! **Tlačidlo** v Stave krabičky ([`tlacidlo`]): „Nainštalovať teraz“, keď je verzia stiahnutá alebo pripravená na
//! kľúči; „Stiahnuť a nainštalovať“, keď je známa novšia verzia, ktorá sa ešte nestiahla (teplo, prerušenie, chyba
//! siete). Po potvrdení na obrazovke Domov pošle [`RIADOK_INSTALUJ`]; vlákno kanála zapíše verziu (alebo ju najprv
//! stiahne) a krabička sa reštartuje bezpečným reštartom (`aktualizacia::restart_pouzivatelom`).
//!
//! Riadky denníka a čiernej skrinky (len štruktúra): `AKTUALIZACIA_STIAHNUTA verzia=… ms=…`,
//! `AKTUALIZACIA_INSTALACIA dovod=tlacidlo|restart|pohotovost|vypnutie|noc|dni verzia=…`,
//! `START_V_POHOTOVOSTI dovod=aktualizacia` ([`crate::tichy_start`]).

// Stav krabičky (tlačidlo) a automat vypnutia sú len na 64-bitovom Linuxe
#![cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]

use super::{NOC, OBRAZ_VYPNUTY_PRED_ZAPISOM, PRVA_KONTROLA_PO, Stav, Vysledok, rucna};
use crate::linux::hlas;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Riadok Domova → správca systému: človek potvrdil „Nainštalovať teraz“ (alebo „Stiahnuť a nainštalovať“).
pub const RIADOK_INSTALUJ: &str = "AKTUALIZACIA_NAINSTALUJ";
/// Slovo výsledku pre obrazovku: inštalácia začala – krabička sa reštartuje.
pub const INSTALUJE: &str = "instaluje";
/// **H482:** slovo výsledku pre obrazovku: reštart do novej verzie nezačal – práve prebieha iný reštart alebo
/// vypnutie (verzia ostáva stiahnutá a nainštaluje sa pri ďalšej príležitosti).
pub const CAKA_NA_RESTART: &str = "caka_na_restart";
/// **H482 (audit Fable):** odstup ďalšieho pokusu o zápis verzie z pamäte na kľúč po 1. a 2. chybe zápisu (predtým
/// každých 60 s – každé zobudenie vlákna kanála, so zápisom na 1. oddiel a riadkom čiernej skrinky zakaždým).
pub const ODSTUP_PO_CHYBE_ZAPISU: [Duration; 2] = [Duration::from_secs(10 * 60), Duration::from_secs(3600)];
/// **H482:** po toľkých chybách zápisu sa verzia z pamäte zahodí – kanál ju neskôr stiahne znova bežnou cestou.
pub const NAJVIAC_CHYB_ZAPISU: u32 = 3;
/// Stav aktualizácie pre obrazovku Stav krabičky (Domov ho číta pri obnove údajov; `/run` je v pamäti).
pub const SUBOR_STAVU: &str = "/run/sklenik/aktualizacia";
/// Pri štarte: ako často sa pozrieť, či už je čas zo siete (len kým nie je, najviac [`PRVA_KONTROLA_PO`]).
pub const CAKANIE_NA_CAS: Duration = Duration::from_secs(10);

/// Prečo sa verzia zapisuje na kľúč (slovo riadku `AKTUALIZACIA_INSTALACIA dovod=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dovod {
    /// tlačidlo Nainštalovať teraz v Stave krabičky
    Tlacidlo,
    /// Reštartovať z ponuky vypnutia
    Restart,
    /// obraz vypnutý nečinnosťou alebo spiacim televízorom aspoň 10 min
    Pohotovost,
    /// „Vypnúť“ (pohotovosť H382) aspoň 10 min
    Vypnutie,
    /// noc 3–5 h
    Noc,
    /// druhý deň čakania – kedykoľvek mimo filmu
    Dni,
}

impl Dovod {
    pub fn slovo(self) -> &'static str {
        match self {
            Dovod::Tlacidlo => "tlacidlo",
            Dovod::Restart => "restart",
            Dovod::Pohotovost => "pohotovost",
            Dovod::Vypnutie => "vypnutie",
            Dovod::Noc => "noc",
            Dovod::Dni => "dni",
        }
    }
}

/// Tlačidlo v Stave krabičky.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tlacidlo {
    /// novšia verzia je známa, ešte nie je stiahnutá – „Stiahnuť a nainštalovať“
    Stiahnut(String),
    /// verzia je stiahnutá (v pamäti) alebo pripravená na kľúči – „Nainštalovať teraz“
    Nainstalovat(String),
}

/// **Kedy prvá kontrola po štarte:** čas zo siete (alebo ručná žiadosť), najneskôr po [`PRVA_KONTROLA_PO`].
pub fn prva_kontrola(cas_zo_siete: bool, od_startu: Duration, rucne: bool) -> bool {
    cas_zo_siete || rucne || od_startu >= PRVA_KONTROLA_PO
}

/// **Kedy zapisovať verziu z pamäte na kľúč** (bez tlačidla a Reštartovať): okno zápisu H356
/// (`super::okno_zapisu` – rovnaké podmienky, skúška to stráži) s dôvodom; `pohotovost` – automat vypnutia je
/// v pohotovosti („Vypnúť“). `None` = teraz nie.
pub fn dovod_zapisu(s: &Stav, obraz_vypnuty: Duration, okno_dni: u32, pohotovost: bool) -> Option<Dovod> {
    if !super::okno_zapisu(s, obraz_vypnuty, okno_dni) {
        return None;
    }
    if s.obraz_vypnuty && obraz_vypnuty >= OBRAZ_VYPNUTY_PRED_ZAPISOM {
        return Some(if pohotovost { Dovod::Vypnutie } else { Dovod::Pohotovost });
    }
    if s.miestne_s.is_some_and(|m| NOC.contains(&m.rem_euclid(86_400))) {
        return Some(Dovod::Noc);
    }
    Some(Dovod::Dni)
}

/// **Tichý reštart:** stiahnutá verzia sa v tejto chvíli zapíše a krabička sa reštartuje tak, že nabehne späť do
/// pohotovosti – okno zápisu, reštart smie (`super::smie_restart`) a obraz je vypnutý.
pub fn tichy_restart(s: &Stav, obraz_vypnuty: Duration, okno_dni: u32) -> bool {
    s.obraz_vypnuty && dovod_zapisu(s, obraz_vypnuty, okno_dni, false).is_some() && super::smie_restart(s)
}

/// **Tlačidlo** zo stavu: pripravená na kľúči alebo v pamäti → Nainštalovať teraz; známa novšia → Stiahnuť
/// a nainštalovať; počas filmu nič.
pub fn tlacidlo(
    pripravena: Option<&str>,
    v_pamati: Option<&str>,
    nova: Option<&str>,
    film: bool,
) -> Option<Tlacidlo> {
    if film {
        return None;
    }
    match (pripravena.or(v_pamati), nova) {
        (Some(v), _) => Some(Tlacidlo::Nainstalovat(v.to_string())),
        (None, Some(v)) => Some(Tlacidlo::Stiahnut(v.to_string())),
        (None, None) => None,
    }
}

/// Text súboru [`SUBOR_STAVU`].
pub fn text_stavu(t: Option<&Tlacidlo>) -> String {
    match t {
        Some(Tlacidlo::Nainstalovat(v)) => format!("tlacidlo=nainstalovat\nverzia={v}\n"),
        Some(Tlacidlo::Stiahnut(v)) => format!("tlacidlo=stiahnut\nverzia={v}\n"),
        None => String::new(),
    }
}

/// Tlačidlo zo súboru [`SUBOR_STAVU`] (Domov).
pub fn tlacidlo_z_textu(t: &str) -> Option<Tlacidlo> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let v = pole("verzia").filter(|v| !v.is_empty())?.to_string();
    match pole("tlacidlo")? {
        "nainstalovat" => Some(Tlacidlo::Nainstalovat(v)),
        "stiahnut" => Some(Tlacidlo::Stiahnut(v)),
        _ => None,
    }
}

/// Riadok `AKTUALIZACIA_STIAHNUTA`.
pub fn riadok_stiahnuta(v: &str, ms: u128) -> String {
    format!("AKTUALIZACIA_STIAHNUTA verzia={v} ms={ms} (H470)")
}

/// Riadok `AKTUALIZACIA_INSTALACIA`.
pub fn riadok_instalacia(d: Dovod, v: &str) -> String {
    format!("AKTUALIZACIA_INSTALACIA dovod={} verzia={v} (H470)", d.slovo())
}

/// **H482:** čo po chybe zápisu verzie z pamäte na kľúč.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoChybeZapisu {
    /// ďalší pokus najskôr o toľko
    Caka(Duration),
    /// verziu z pamäte zahodiť (stiahne sa znova bežnou cestou)
    Zahodit,
}

/// **H482 (audit Fable) – odstup pokusov o zápis z pamäte na kľúč** (čistá logika): po 1. chybe 10 min, po 2. 1 h, po
/// [`NAJVIAC_CHYB_ZAPISU`]. zahodiť. Počíta sa pre jednu verziu – iná verzia začína od nuly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OdstupZapisu {
    verzia: Option<String>,
    chyby: u32,
    dalsi: Option<Instant>,
}

impl OdstupZapisu {
    /// Smie sa verzia `v` v čase `teraz` skúsiť zapísať?
    pub fn smie(&self, v: &str, teraz: Instant) -> bool {
        self.verzia.as_deref() != Some(v) || self.dalsi.is_none_or(|t| teraz >= t)
    }

    /// Zápis verzie `v` zlyhal v čase `teraz`.
    pub fn chyba(&mut self, v: &str, teraz: Instant) -> PoChybeZapisu {
        if self.verzia.as_deref() != Some(v) {
            *self = OdstupZapisu { verzia: Some(v.to_string()), ..OdstupZapisu::default() };
        }
        self.chyby += 1;
        match ODSTUP_PO_CHYBE_ZAPISU.get(self.chyby as usize - 1) {
            Some(&d) if self.chyby < NAJVIAC_CHYB_ZAPISU => {
                self.dalsi = Some(teraz + d);
                PoChybeZapisu::Caka(d)
            }
            _ => {
                *self = OdstupZapisu::default();
                PoChybeZapisu::Zahodit
            }
        }
    }

    /// Zápis sa podaril (alebo verzia už nie je v pamäti) – od nuly.
    pub fn vynuluj(&mut self) {
        *self = OdstupZapisu::default();
    }

    /// Počet chýb zápisu verzie, ktorá sa práve skúša.
    pub fn chyby(&self) -> u32 {
        self.chyby
    }
}

/// Riadok `AKTUALIZACIA_ZAPIS_CHYBA` (len pri zmene stavu – pri každej chybe, nie každú minútu).
pub fn riadok_chyby_zapisu(v: &str, chyba: u32, po: PoChybeZapisu) -> String {
    match po {
        PoChybeZapisu::Caka(d) => {
            format!("AKTUALIZACIA_ZAPIS_CHYBA verzia={v} chyba={chyba} dalsi_pokus_s={} (H482)", d.as_secs())
        }
        PoChybeZapisu::Zahodit => {
            format!("AKTUALIZACIA_ZAPIS_CHYBA verzia={v} chyba={chyba} zahodena_z_pamate=ano (H482)")
        }
    }
}

// ---------------------------------------------------------------- stav vlákna kanála

/// Novšia verzia, o ktorej kanál vie (posudok ju pustil), aj keď sa ešte nestiahla.
static NOVA: Mutex<Option<String>> = Mutex::new(None);
/// Človek potvrdil Nainštalovať teraz – vlákno kanála ho vybaví pri najbližšom zobudení.
static INSTALOVAT: AtomicBool = AtomicBool::new(false);
/// Posledný text [`SUBOR_STAVU`] (zapisuje sa len pri zmene).
static ZVEREJNENE: Mutex<Option<String>> = Mutex::new(None);
/// **H482:** odstup pokusov o zápis z pamäte po chybe.
static ODSTUP: Mutex<OdstupZapisu> = Mutex::new(OdstupZapisu { verzia: None, chyby: 0, dalsi: None });
/// **H482:** výsledok poslednej žiadosti Nainštalovať teraz z kola kanála (`Some(true)` – reštart začal) pre
/// [`slovo_pre_obrazovku`]; berie sa raz.
static INSTALACIA_ZACALA: Mutex<Option<bool>> = Mutex::new(None);

/// Domov: človek potvrdil Nainštalovať teraz (`rucna::krok` – zobudí vlákno ako ručná kontrola).
pub fn ziadost_instalacie() {
    INSTALOVAT.store(true, Ordering::SeqCst);
}

/// Ručná žiadosť nemohla začať (teplo, film) – žiadosť o inštaláciu tiež padá (človek dostane vetu a môže znova).
pub fn odloz() {
    INSTALOVAT.store(false, Ordering::SeqCst);
}

/// Pri štarte vlákna kanála: čaká na čas zo siete ([`prva_kontrola`]); ručná žiadosť zobudí hneď.
pub fn cakaj_na_prvu_kontrolu() {
    let od = Instant::now();
    while !prva_kontrola(super::miestny_cas().is_some(), od.elapsed(), rucna::caka()) {
        rucna::cakaj(CAKANIE_NA_CAS);
    }
    hlas(&format!(
        "aktualizácie (H470): prvá kontrola {:.0} s po spustení kanála ({})",
        od.elapsed().as_secs_f64(),
        if super::miestny_cas().is_some() {
            "čas zo siete je"
        } else {
            "bez času zo siete – najneskorší termín"
        }
    ));
}

/// Dôvod zápisu na kľúč v tejto chvíli (kolo kanála: rovno na kľúč, inak do pamäte): tlačidlo, alebo okno zápisu.
pub fn dovod_teraz(s: Option<Stav>, obraz_vypnuty: Duration, okno_dni: u32) -> Option<Dovod> {
    if INSTALOVAT.load(Ordering::SeqCst) {
        return Some(Dovod::Tlacidlo);
    }
    s.and_then(|s| dovod_zapisu(&s, obraz_vypnuty, okno_dni, crate::tichy_start::v_pohotovosti()))
}

/// Príprava verzie `v` v kole kanála (`super::kolo` → `priprav`): s dôvodom `zapisat` rovno na kľúč (cesta R264),
/// inak do pamäte. Riadky `AKTUALIZACIA_STIAHNUTA` a `AKTUALIZACIA_INSTALACIA`, keď sa naozaj sťahovalo či zapisovalo.
pub fn priprav(v: &str, stiahni: &mut super::Stiahni<'_>, zapisat: Option<Dovod>) -> Result<bool, String> {
    *crate::posledna_sanca::zamkni(&NOVA) = Some(v.to_string());
    let t = Instant::now();
    let mut stiahnute = false;
    let mut s = || {
        stiahnute = true;
        stiahni()
    };
    let r = match zapisat {
        Some(_) => crate::aktualizacia::priprav_z_kanala(v, &mut s),
        None => crate::aktualizacia::stiahni_do_pamate(v, &mut s),
    };
    if r == Ok(true) && stiahnute {
        hlas(&riadok_stiahnuta(v, t.elapsed().as_millis()));
        if let Some(d) = zapisat {
            hlas(&riadok_instalacia(d, v));
        }
    }
    r
}

/// Po kole kanála: pripravená verzia, ktorá ostala len v pamäti, je [`Vysledok::Stiahnuta`]; žiadosť o inštaláciu
/// sa vybaví (reštart, keď je verzia na kľúči), inak padá. Známa novšia verzia sa zabudne, keď kolo povie, že nič nie je.
pub fn po_kole(v: Vysledok) -> Vysledok {
    let v = match v {
        Vysledok::Pripravena(x) if crate::aktualizacia::v_pamati().as_deref() == Some(x.as_str()) => {
            Vysledok::Stiahnuta(x)
        }
        v => v,
    };
    if !matches!(
        v,
        Vysledok::Pripravena(_) | Vysledok::Stiahnuta(_) | Vysledok::Chyba(_) | Vysledok::Prerusene
    ) {
        *crate::posledna_sanca::zamkni(&NOVA) = None;
    }
    if INSTALOVAT.swap(false, Ordering::SeqCst) {
        match &v {
            Vysledok::Pripravena(_) | Vysledok::Stiahnuta(_) => {
                *crate::posledna_sanca::zamkni(&INSTALACIA_ZACALA) = Some(instaluj());
            }
            _ => hlas("aktualizácie (H470): Nainštalovať teraz – nová verzia nie je, nič sa nereštartuje"),
        }
    }
    v
}

/// Slovo pre obrazovku (ručná kontrola a Nainštalovať teraz). **H482 (audit Fable):** [`INSTALUJE`] len keď reštart
/// z tohto kola naozaj začal; keď nezačal (prebieha iný reštart), [`CAKA_NA_RESTART`]; inak slovo výsledku.
pub fn slovo_pre_obrazovku(v: &Vysledok) -> &'static str {
    let zacala = crate::posledna_sanca::zamkni(&INSTALACIA_ZACALA).take();
    slovo_z(v, zacala)
}

/// [`slovo_pre_obrazovku`] zo stavu (čistá logika): `zacala` – výsledok žiadosti Nainštalovať teraz v tomto kole.
pub fn slovo_z(v: &Vysledok, zacala: Option<bool>) -> &'static str {
    match (v, zacala) {
        (Vysledok::Pripravena(_) | Vysledok::Stiahnuta(_), Some(true)) => INSTALUJE,
        (Vysledok::Pripravena(_) | Vysledok::Stiahnuta(_), Some(false)) => CAKA_NA_RESTART,
        (v, _) => super::slovo_vysledku(v),
    }
}

/// Inštalácia hneď: bezpečný reštart – verziu z pamäte najprv zapíše ([`zapis_pred_restartom`]). **H482:** `true` –
/// reštart naozaj začal; `false` – prebieha iný reštart alebo vypnutie (nič sa nezačalo).
fn instaluj() -> bool {
    hlas("aktualizácie (H470): Nainštalovať teraz – zápis na kľúč a reštart do novej verzie");
    INSTALOVAT.store(true, Ordering::SeqCst);
    if crate::aktualizacia::restart_pouzivatelom() {
        return true;
    }
    INSTALOVAT.store(false, Ordering::SeqCst);
    hlas("aktualizácie (H482): Nainštalovať teraz – reštart nezačal (prebieha iný reštart), verzia čaká");
    false
}

/// **Krok vlákna kanála** (každé zobudenie – 60 s alebo ručná žiadosť; žiadny časovač navyše): Nainštalovať teraz,
/// keď je verzia stiahnutá alebo na kľúči (bez siete); inak zápis verzie z pamäte v bezpečnej chvíli (len pod prahom
/// tepla – `smie`; **H482:** nie počas hybridu a klonu karty a po chybe zápisu až po odstupe [`OdstupZapisu`]); stav
/// pre obrazovku.
pub fn krok(s: Option<Stav>, obraz_vypnuty: Duration, okno_dni: u32, smie: bool) {
    let mame = crate::aktualizacia::v_pamati().is_some() || crate::aktualizacia::pripravena().is_some();
    let v_pamati = crate::aktualizacia::v_pamati();
    if INSTALOVAT.load(Ordering::SeqCst) && mame && s.is_some_and(|s| !s.film) {
        INSTALOVAT.store(false, Ordering::SeqCst);
        rucna::zacni();
        let slovo = if instaluj() { INSTALUJE } else { CAKA_NA_RESTART };
        rucna::skonci(slovo);
    } else if smie
        && crate::aktualizacia::zapis_z_pamate_smie()
        && let Some(v) = v_pamati
        && crate::posledna_sanca::zamkni(&ODSTUP).smie(&v, Instant::now())
        && let Some(d) =
            s.and_then(|s| dovod_zapisu(&s, obraz_vypnuty, okno_dni, crate::tichy_start::v_pohotovosti()))
    {
        let tichy = s.is_some_and(|s| tichy_restart(&s, obraz_vypnuty, okno_dni));
        zapis(d, tichy);
    }
    zverejni();
}

/// Zápis verzie z pamäte na kľúč s dôvodom `d` (reštart potom príde sám, keď sa nepozerá – pri vypnutom obraze tichý).
/// **H482:** po chybe karty odstup [`OdstupZapisu`] (10 min, 1 h, potom sa verzia z pamäte zahodí).
fn zapis(d: Dovod, tichy: bool) {
    let Some(v) = crate::aktualizacia::v_pamati() else { return };
    hlas(&format!("{} tichy_restart={}", riadok_instalacia(d, &v), if tichy { "ano" } else { "nie" }));
    match crate::aktualizacia::zapis_z_pamate() {
        Ok(_) => crate::posledna_sanca::zamkni(&ODSTUP).vynuluj(),
        Err(crate::aktualizacia::ChybaZapisu::Karta(e)) => {
            let mut o = crate::posledna_sanca::zamkni(&ODSTUP);
            let po = o.chyba(&v, Instant::now());
            let chyba = if po == PoChybeZapisu::Zahodit { NAJVIAC_CHYB_ZAPISU } else { o.chyby() };
            drop(o);
            if po == PoChybeZapisu::Zahodit {
                crate::aktualizacia::zahod_z_pamate(&v);
            }
            hlas(&format!("{} – {e}", riadok_chyby_zapisu(&v, chyba, po)));
        }
        Err(e) => {
            // nezmestí sa – zahodená (odstup od nuly); hybrid alebo klon – ostala v pamäti, odstup sa nemení
            if matches!(e, crate::aktualizacia::ChybaZapisu::Nezmesti(_)) {
                crate::posledna_sanca::zamkni(&ODSTUP).vynuluj();
            }
            hlas(&format!("aktualizácie (H470): verzia {v} sa na kľúč nezapísala ({e})"));
        }
    }
}

/// **Reštart človekom** (Reštartovať z ponuky alebo Nainštalovať teraz – vlákno `aktualizacia::restart_pouzivatelom`):
/// verzia z pamäte ide na kľúč pred reštartom (na TV „Dokončujem aktualizáciu…“), štartér ju potom spustí na skúšku.
pub fn zapis_pred_restartom() {
    let tlacidlo = INSTALOVAT.swap(false, Ordering::SeqCst);
    let Some(v) = crate::aktualizacia::v_pamati() else { return };
    crate::vypnutie::nastav_fazu(crate::vypnutie::Faza::CakaNaAktualizaciu);
    hlas(&riadok_instalacia(if tlacidlo { Dovod::Tlacidlo } else { Dovod::Restart }, &v));
    if let Err(e) = crate::aktualizacia::zapis_z_pamate() {
        hlas(&format!("aktualizácie (H470): verzia {v} sa pred reštartom nezapísala ({e})"));
    }
}

/// Stav pre obrazovku Stav krabičky do [`SUBOR_STAVU`] – len pri zmene.
pub fn zverejni() {
    let nova = crate::posledna_sanca::zamkni(&NOVA).clone();
    let t = tlacidlo(
        crate::aktualizacia::pripravena().as_deref(),
        crate::aktualizacia::v_pamati().as_deref(),
        nova.as_deref(),
        false,
    );
    let text = text_stavu(t.as_ref());
    let mut z = crate::posledna_sanca::zamkni(&ZVEREJNENE);
    if z.as_deref() == Some(text.as_str()) {
        return;
    }
    let _ = std::fs::create_dir_all("/run/sklenik");
    if std::fs::write(SUBOR_STAVU, &text).is_ok() {
        *z = Some(text);
    }
}

#[cfg(test)]
mod skusky {
    use super::super::OKNO_DNI;
    use super::*;

    fn pokoj() -> Stav {
        Stav {
            film: false,
            obraz_vypnuty: true,
            necinnost: Duration::from_secs(20 * 60),
            miestne_s: Some(15 * 3600),
            teplota: Some(50.0),
        }
    }

    fn min(m: u64) -> Duration {
        Duration::from_secs(m * 60)
    }

    /// **Kedy kontrolovať:** hneď s časom zo siete (nie po 10 min); bez neho najneskôr po 10 min; ručná žiadosť hneď.
    #[test]
    fn h470_prva_kontrola_hned() {
        assert!(prva_kontrola(true, Duration::ZERO, false), "čas zo siete – hneď");
        assert!(!prva_kontrola(false, min(9), false), "bez času ešte nie");
        assert!(prva_kontrola(false, PRVA_KONTROLA_PO, false), "najneskôr po 10 min");
        assert!(prva_kontrola(false, Duration::ZERO, true), "Skontrolovať teraz");
    }

    /// **Kedy zapisovať:** to isté okno ako H356 (skúška porovná so `super::okno_zapisu` pre veľa stavov), s dôvodom;
    /// po „Vypnúť“ až po 10 min (predlžovačka), nikdy počas filmu; na druhý deň čakania kedykoľvek.
    #[test]
    fn h470_kedy_zapisovat() {
        let p = pokoj();
        assert_eq!(dovod_zapisu(&p, min(10), 0, true), Some(Dovod::Vypnutie));
        assert_eq!(dovod_zapisu(&p, min(10), 0, false), Some(Dovod::Pohotovost));
        assert_eq!(dovod_zapisu(&p, min(9), 0, true), None, "hneď po Vypnúť nie (predlžovačka)");
        let den = Stav { obraz_vypnuty: false, ..p };
        assert_eq!(dovod_zapisu(&den, min(60), 0, false), None, "cez deň pri zapnutom obraze nie");
        assert_eq!(
            dovod_zapisu(&Stav { miestne_s: Some(4 * 3600), ..den }, min(0), 0, false),
            Some(Dovod::Noc)
        );
        assert_eq!(dovod_zapisu(&den, min(0), OKNO_DNI, false), Some(Dovod::Dni), "druhý deň čakania");
        assert_eq!(OKNO_DNI, 2, "H470: na druhý deň, nie po 3 dňoch");
        assert_eq!(dovod_zapisu(&Stav { film: true, ..p }, min(60), 99, true), None, "film nikdy");
        for film in [false, true] {
            for vyp in [false, true] {
                for hod in [None, Some(1), Some(3), Some(4), Some(5), Some(23)] {
                    for (m, d) in [(0, 0), (9, 1), (10, 1), (30, 2), (60, 5)] {
                        let s = Stav { film, obraz_vypnuty: vyp, miestne_s: hod.map(|h| h * 3600 + 60), ..p };
                        assert_eq!(
                            dovod_zapisu(&s, min(m), d, false).is_some(),
                            super::super::okno_zapisu(&s, min(m), d),
                            "{s:?} {m} min {d} dní"
                        );
                    }
                }
            }
        }
    }

    /// **Tichý reštart:** verzia v pamäti, pohotovosť ≥ 10 min, bez filmu a klávesu → zápis a reštart, pri ktorom je
    /// obraz vypnutý (značka tichého štartu); kláves pred 5 min, film alebo len 5 min pohotovosti → nie.
    #[test]
    fn h470_kedy_tichy_restart() {
        let p = pokoj();
        assert!(tichy_restart(&p, min(10), 0));
        assert_eq!(
            crate::tichy_start::tichy_z(2, p.obraz_vypnuty).map(|z| z.tv),
            Some(true),
            "značka do súboru pred"
        );
        assert!(!tichy_restart(&p, min(5), 0), "len 5 min pohotovosti");
        assert!(!tichy_restart(&Stav { film: true, ..p }, min(30), 0), "film");
        assert!(!tichy_restart(&Stav { necinnost: min(5), ..p }, min(30), 0), "kláves pred 5 min");
        let noc = Stav { obraz_vypnuty: false, miestne_s: Some(4 * 3600), ..p };
        assert!(!tichy_restart(&noc, min(0), 0), "noc so zapnutým obrazom – reštart smie, ale nie je tichý");
        assert!(super::super::smie_restart(&noc));
    }

    /// **Tlačidlo:** stiahnutá alebo pripravená → Nainštalovať teraz; len známa → Stiahnuť a nainštalovať; počas
    /// filmu nič; súbor stavu pre Domov tam a späť.
    #[test]
    fn h470_tlacidlo_a_subor_stavu() {
        let n = |v: &str| Some(Tlacidlo::Nainstalovat(v.into()));
        assert_eq!(tlacidlo(Some("a1"), None, None, false), n("a1"));
        assert_eq!(tlacidlo(None, Some("b2"), Some("b2"), false), n("b2"));
        assert_eq!(tlacidlo(None, None, Some("c3"), false), Some(Tlacidlo::Stiahnut("c3".into())));
        assert_eq!(tlacidlo(None, None, None, false), None);
        assert_eq!(tlacidlo(Some("a1"), None, None, true), None, "počas filmu sa neukáže");
        for t in [None, n("abc1234"), Some(Tlacidlo::Stiahnut("def5678".into()))] {
            assert_eq!(tlacidlo_z_textu(&text_stavu(t.as_ref())), t);
        }
        assert_eq!(tlacidlo_z_textu("tlacidlo=nieco\nverzia=a\n"), None);
        assert_eq!(tlacidlo_z_textu("tlacidlo=nainstalovat\n"), None, "bez verzie nič");
    }

    /// **H482 (audit Fable):** zlyhaný zápis z pamäte sa neopakuje každých 60 s – po 1. chybe 10 min, po 2. 1 h, po 3.
    /// sa verzia z pamäte zahodí (stiahne sa znova bežnou cestou); iná verzia začína od nuly; úspech vynuluje.
    #[test]
    fn h482_odstup_po_chybe_zapisu() {
        let t0 = Instant::now();
        let mut o = OdstupZapisu::default();
        assert!(o.smie("a1", t0), "bez chyby hneď");
        assert_eq!(o.chyba("a1", t0), PoChybeZapisu::Caka(min(10)));
        for m in [1, 5, 9] {
            assert!(!o.smie("a1", t0 + min(m)), "{m} min po 1. chybe ešte nie (predtým každú minútu)");
        }
        assert!(o.smie("a1", t0 + min(10)));
        assert!(o.smie("b2", t0 + min(1)), "iná verzia nečaká");
        assert_eq!(o.chyba("a1", t0 + min(10)), PoChybeZapisu::Caka(min(60)));
        assert!(!o.smie("a1", t0 + min(69)));
        assert!(o.smie("a1", t0 + min(70)));
        assert_eq!(o.chyba("a1", t0 + min(70)), PoChybeZapisu::Zahodit, "3. chyba – zahodiť");
        assert!(o.smie("a1", t0 + min(70)), "po zahodení od nuly (nová kópia sa smie skúsiť)");
        // za 24 h najviac 3 pokusy (predtým 1440)
        let mut o = OdstupZapisu::default();
        let mut pokusov = 0;
        for m in 0..24 * 60 {
            let t = t0 + min(m);
            if o.smie("c3", t) && o.chyby() < NAJVIAC_CHYB_ZAPISU && pokusov < NAJVIAC_CHYB_ZAPISU {
                pokusov += 1;
                let _ = o.chyba("c3", t);
            }
        }
        assert_eq!(pokusov, 3);
        // iná verzia a úspech – od nuly
        let mut o = OdstupZapisu::default();
        let _ = o.chyba("a1", t0);
        assert_eq!(o.chyba("b2", t0), PoChybeZapisu::Caka(min(10)), "iná verzia – 1. chyba");
        o.vynuluj();
        assert!(o.smie("b2", t0));
        let r = riadok_chyby_zapisu("abc1234", 1, PoChybeZapisu::Caka(min(10)));
        assert_eq!(r, "AKTUALIZACIA_ZAPIS_CHYBA verzia=abc1234 chyba=1 dalsi_pokus_s=600 (H482)");
        assert!(crate::cierna_skrinka::je_dolezity(&r), "{r}");
        let r = riadok_chyby_zapisu("abc1234", 3, PoChybeZapisu::Zahodit);
        assert!(r.contains("zahodena_z_pamate=ano"), "{r}");
    }

    /// **H482 (audit Fable):** „inštaluje“ len keď reštart naozaj začal; keď nie (iný reštart prebieha), „čaká na
    /// dokončenie iného reštartu“; bez žiadosti slovo výsledku.
    #[test]
    fn h482_instaluje_len_ked_restart_zacal() {
        let p = Vysledok::Stiahnuta("a1".into());
        assert_eq!(slovo_z(&p, Some(true)), INSTALUJE);
        assert_eq!(slovo_z(&p, Some(false)), CAKA_NA_RESTART);
        assert_eq!(slovo_z(&p, None), "stiahnuta");
        assert_eq!(slovo_z(&Vysledok::Pripravena("a1".into()), Some(false)), CAKA_NA_RESTART);
        assert_eq!(slovo_z(&Vysledok::NieJe, Some(true)), "nie_je");
        assert!(orchidea_tv::stav_krabicky::SLOVA_KONTROLY.contains(&CAKA_NA_RESTART), "Domov má vetu");
        assert!(orchidea_tv::stav_krabicky::SLOVA_KONTROLY.contains(&INSTALUJE));
    }

    /// **H482:** zápis z pamäte počas klonu karty nič neskúša a verzia ostane v pamäti.
    #[test]
    fn h482_zapis_z_pamate_pocas_klonu() {
        crate::aktualizacia::klon_bezi(true);
        assert!(!crate::aktualizacia::zapis_z_pamate_smie());
        assert_eq!(
            crate::aktualizacia::zapis_z_pamate(),
            Err(crate::aktualizacia::ChybaZapisu::Zaneprazdnena)
        );
        crate::aktualizacia::klon_bezi(false);
        assert!(crate::aktualizacia::zapis_z_pamate_smie());
    }

    /// Riadky denníka a čiernej skrinky – štruktúra (čierna skrinka ich berie ako dôležité).
    #[test]
    fn h470_riadky() {
        assert_eq!(riadok_stiahnuta("abc1234", 4200), "AKTUALIZACIA_STIAHNUTA verzia=abc1234 ms=4200 (H470)");
        for (d, s) in [
            (Dovod::Tlacidlo, "tlacidlo"),
            (Dovod::Restart, "restart"),
            (Dovod::Pohotovost, "pohotovost"),
            (Dovod::Vypnutie, "vypnutie"),
            (Dovod::Noc, "noc"),
            (Dovod::Dni, "dni"),
        ] {
            let r = riadok_instalacia(d, "abc1234");
            assert_eq!(r, format!("AKTUALIZACIA_INSTALACIA dovod={s} verzia=abc1234 (H470)"));
            assert!(crate::cierna_skrinka::je_dolezity(&r), "{r}");
        }
        assert!(crate::cierna_skrinka::je_dolezity(&riadok_stiahnuta("a", 1)));
        assert!(crate::cierna_skrinka::je_dolezity(
            "START_V_POHOTOVOSTI dovod=aktualizacia tv_ukazoval_krabicku=nie"
        ));
    }
}
