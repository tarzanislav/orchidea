//! **H363 (A, 22. 12. 2026) – vzdialená správa krabičiek mimo LAN v KLÍČI** (vlastník: „možnosť resetu všetkých
//! nastavení a upload nových nastavení … vzdialená správa“).
//!
//! Len správca (PID 1) v `rezim=pouzivatel`. Príkazy prídu **len** v podpísanom stave kanála H350, ktorý si krabička
//! aj tak raz za 24 h sťahuje ([`zo_stavu_kanala`]) – žiadny port, nič nepočúva. Formát, biely zoznam, adresovanie
//! pseudonymom a jednorazovosť: [`sklenik_korene::sprava`]; postup vlastníka: `docs/vzdialena-sprava.md`.
//!
//! - **`nastav`** – kľúče Domova (`setric_po_min`, `s3_po_starte`) sa zapíšu do volieb Domova na karte (používateľ ich
//!   môže na TV zmeniť) a Domov sa mimo filmu reštartuje; kľúče zo SKLENIK.TXT (`zhasni_min`, `vypni_min`,
//!   `obnova_filmu`, `zvuk_bez_restartu`, `siet_rychlost`) a hlásení H360 idú do **prekryvu** na 2. oddiele
//!   (`ORCHIDEA/HLASENIA/SPRAVA.TXT`, kópia v [`PREKRYV_RUN`] pre Domov a prehrávač) – SKLENIK.TXT sa nemení.
//! - **`nahraj_nastavenia`** – prekryv sa nahradí celý (kľúč, ktorý chýba, má hodnotu zo SKLENIK.TXT, inak
//!   predvolenú); kľúče Domova ako pri `nastav`.
//! - **`reset_nastaveni`** – prekryv sa zmaže a voľby Domova a TV (slot `nastavenia`) sa vrátia na predvolené
//!   ([`reset_domova`]) – **okrem súhlasu s hláseniami**; IPTV, párovanie S3, obec (počasie) ani nastavenia
//!   hlásení H360 sú v iných súboroch a reset ich nečíta ani nepíše.
//! - **`restart_domova`** len mimo filmu; **`restart_krabicky`** len mimo filmu v okne nečinnosti
//!   ([`crate::aktualizacia_pouzivatel::okno_restartu`]) – inak príkaz počká (do `plati_do`). Výsledok sa zapíše
//!   **pred** reštartom; keď sa zapísať nedá, reštart sa nevykoná (žiadna slučka reštartov).
//! - **`odosli_hlasenie_teraz`** – súhrn H360 hneď (len so súhlasom `hlasenia_von`).
//!
//! Výsledok každého príkazu: riadok `SPRAVA_PRIKAZ id=… prikaz=… vysledok=…` (denník a čierna skrinka) a riadky
//! `prikaz id=… meno=… vysledok=…` v najbližšom súhrne H360 ([`na_hlasenie`]).
//!
//! **Kedy platí:** hlásenia hneď; `obnova_filmu` a `zvuk_bez_restartu` pri ďalšom filme; kľúče Domova po jeho
//! reštarte (automaticky); `zhasni_min`, `vypni_min` a `siet_rychlost` po reštarte krabičky (`restart_krabicky`).

#![cfg_attr(not(target_pointer_width = "64"), allow(dead_code))]

use crate::nastavenia_tv::{self as nt, UlozeneNastavenia};
use sklenik_korene::sprava::{self as sp, MenoPrikazu, Prikaz, Rozhodnutie, Vykonane};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Vybavené príkazy na 2. oddiele (v priečinku hlásení H360 `ORCHIDEA/HLASENIA`).
pub const SUBOR_PRIKAZOV: &str = "PRIKAZY.TXT";
/// Prekryv nastavení správy na 2. oddiele.
pub const SUBOR_SPRAVY: &str = "SPRAVA.TXT";
/// Kópia prekryvu pre ostatné procesy KLÍČA (Domov, prehrávač) – `/run` (pamäť, po štarte ju PID 1 zapíše znova).
pub const PREKRYV_RUN: &str = "/run/sklenik/sprava-nastavenia.txt";

/// Čo urobiť po zápise výsledkov (reštarty až potom – výsledok musí byť na karte).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Akcia {
    HlasenieTeraz,
    RestartDomova,
    RestartKrabicky,
}

/// Stav krabičky, od ktorého závisí, či sa príkaz vykoná teraz.
pub trait Prostredie {
    /// beží film (Domov alebo prehrávač)
    fn film(&self) -> bool;
    /// okno nečinnosti pre reštart krabičky (nikto sa nepozerá – ako reštart do novej verzie H350)
    fn okno_restartu(&self) -> bool;
}

/// Úložisko správy: súbory v priečinku hlásení na 2. oddiele a voľby Domova (slot `nastavenia`).
pub trait Ulozisko {
    /// obsah súboru `meno`; `Ok(None)` = súbor nie je
    fn citaj(&self, meno: &str) -> io::Result<Option<String>>;
    /// zapíše (atomicky) alebo zmaže (`None`) súbor `meno`
    fn zapis(&self, meno: &str, obsah: Option<&str>) -> io::Result<()>;
    fn citaj_domov(&self) -> io::Result<UlozeneNastavenia>;
    fn zapis_domov(&self, n: &UlozeneNastavenia) -> io::Result<()>;
}

/// **Reset volieb Domova a TV:** všetko predvolené okrem súhlasu s hláseniami (`hlasenia_von` – rozhoduje len
/// používateľ). Iné sloty karty (počasie a obec, párovanie S3, IPTV) sa nečítajú ani nepíšu.
pub fn reset_domova(u: &UlozeneNastavenia) -> UlozeneNastavenia {
    UlozeneNastavenia { hlasenia_von: u.hlasenia_von, ..UlozeneNastavenia::default() }
}

/// Kľúče Domova z príkazu do volieb Domova (`setric_po_min`, `s3_po_starte`); vráti, či sa niečo zmenilo.
pub fn nastav_domov(u: &mut UlozeneNastavenia, h: &BTreeMap<String, String>) -> bool {
    let pred = u.clone();
    for (k, v) in h {
        match k.as_str() {
            "setric_po_min" => {
                if let Some(m) = nt::po_min_z_textu(v) {
                    u.setric.get_or_insert_with(|| nt::setric_pouzivatela(true)).po_min = m;
                }
            }
            "s3_po_starte" => u.s3_po_starte = Some(v == "ano"),
            _ => {}
        }
    }
    *u != pred
}

/// **Prekryv nastavení zo SKLENIK.TXT** (len obraz u používateľa – na krabičkách vlastníka nič): vráti zmenené kľúče.
pub fn uplatni(n: &mut sklenik_karta::NastavenieZariadenia, p: &BTreeMap<String, String>) -> Vec<String> {
    if !n.pouzivatel {
        return Vec::new();
    }
    let mut zmenene = Vec::new();
    for (k, v) in p {
        let ok = match k.as_str() {
            "zhasni_min" => v.parse().map(|m| n.zhasni_min = Some(m)).is_ok(),
            "vypni_min" => v.parse().map(|m| n.vypni_min = Some(m)).is_ok(),
            "obnova_filmu" => {
                sklenik_karta::ObnovaFilmu::z_textu(v).map(|o| n.obnova_filmu = Some(o)).is_some()
            }
            "zvuk_bez_restartu" => {
                n.vypnute.retain(|x| x != k);
                if v == "nie" {
                    n.vypnute.push(k.clone());
                }
                true
            }
            "siet_rychlost" => {
                n.siet_rychlost = v.parse().ok();
                true
            }
            _ => false,
        };
        if ok {
            zmenene.push(format!("{k}={v}"));
        }
    }
    zmenene
}

/// Prekryv z kópie v `/run` (ostatné procesy KLÍČA – Domov, prehrávač); bez súboru prázdny.
pub fn prekryv_z(cesta: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(cesta).map(|t| sp::prekryv_z_textu(&t)).unwrap_or_default()
}

/// Prekryv z [`PREKRYV_RUN`] do nastavenia prečítaného zo SKLENIK.TXT (KLÍČ, Domov, prehrávač).
pub fn uplatni_z_run(n: &mut sklenik_karta::NastavenieZariadenia) {
    if n.pouzivatel {
        let p = prekryv_z(Path::new(PREKRYV_RUN));
        if !p.is_empty() {
            uplatni(n, &p);
        }
    }
}

/// Výsledok jedného spracovania príkazov.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Spracovanie {
    /// riadky do denníka (aj čiernej skrinky)
    pub riadky: Vec<String>,
    /// akcie po zápise (bez opakovania)
    pub akcie: BTreeSet<Akcia>,
    /// príkazy, ktoré počkajú (film, nečinnosť, hodiny)
    pub cakajuce: Vec<Prikaz>,
    /// nový prekryv (keď sa zmenil)
    pub prekryv: Option<BTreeMap<String, String>>,
}

/// **Spracuje príkazy** (už overené podpisom) pre krabičku `pseudonym` v čase `teraz`: posúdi ich, vykoná, zapíše
/// výsledky do `vykonane` aj na kartu; reštarty sú len v [`Spracovanie::akcie`] (vykoná ich volajúci po návrate).
/// `ohlasene` – id odložených príkazov, ktoré už majú riadok v denníku (aby sa neopakoval každú minútu).
pub fn spracuj(
    prikazy: &[Prikaz],
    pseudonym: &str,
    teraz: u64,
    vykonane: &mut Vykonane,
    ohlasene: &mut BTreeSet<u64>,
    u: &impl Ulozisko,
    pr: &impl Prostredie,
) -> Spracovanie {
    let mut s = Spracovanie::default();
    let mut zmena = false;
    vykonane.precisti(teraz);
    for p in prikazy {
        let vysledok = match sp::posud(p, pseudonym, teraz, vykonane) {
            Rozhodnutie::InaKrabicka | Rozhodnutie::UzVybaveny => continue,
            Rozhodnutie::Pockaj => {
                odloz(&mut s, ohlasene, p, "hodiny krabičky ešte nie sú platné");
                continue;
            }
            Rozhodnutie::Vyprsal => "vyprsal".to_string(),
            Rozhodnutie::PrilisDlhaPlatnost => "odmietnuty_platnost".to_string(),
            Rozhodnutie::Vykonaj => match vykonaj(p, u, pr, &mut s, ohlasene) {
                Some(v) => v,
                None => continue,
            },
        };
        vykonane.zapis(p, teraz, &vysledok);
        ohlasene.remove(&p.id);
        s.riadky.push(format!(
            "SPRAVA_PRIKAZ id={} prikaz={} vysledok={} (H363)",
            p.id,
            p.meno.slovo(),
            sp::slovo_vysledku(&vysledok)
        ));
        zmena = true;
    }
    if zmena && let Err(e) = u.zapis(SUBOR_PRIKAZOV, Some(&vykonane.text())) {
        s.riadky.push(format!("SPRAVA_PRIKAZ chyba zápisu vybavených príkazov ({e}) (H363)"));
        // bez záznamu na karte by sa reštart po štarte opakoval – nevykoná sa
        if s.akcie.remove(&Akcia::RestartKrabicky) {
            s.riadky.push("SPRAVA_PRIKAZ reštart krabičky NEVYKONANÝ – výsledok sa nezapísal (H363)".into());
            for z in
                vykonane.zaznamy.values_mut().filter(|z| z.prikaz == MenoPrikazu::RestartKrabicky.slovo())
            {
                if z.vysledok == "ok" {
                    z.vysledok = "chyba_zapisu".into();
                }
            }
        }
    }
    s
}

fn odloz(s: &mut Spracovanie, ohlasene: &mut BTreeSet<u64>, p: &Prikaz, dovod: &str) {
    if ohlasene.insert(p.id) {
        s.riadky.push(format!(
            "SPRAVA_PRIKAZ id={} prikaz={} počká – {dovod} (platí do {}) (H363)",
            p.id,
            p.meno.slovo(),
            p.plati_do
        ));
    }
    s.cakajuce.push(p.clone());
}

/// Vykoná jeden príkaz; `None` = počká (film, nečinnosť).
fn vykonaj(
    p: &Prikaz,
    u: &impl Ulozisko,
    pr: &impl Prostredie,
    s: &mut Spracovanie,
    ohlasene: &mut BTreeSet<u64>,
) -> Option<String> {
    let mut chyby: Vec<String> = Vec::new();
    match p.meno {
        MenoPrikazu::Nastav | MenoPrikazu::NahrajNastavenia => {
            let (domov, prekryv) = sp::rozdel(&p.hodnoty);
            let nahraj = p.meno == MenoPrikazu::NahrajNastavenia;
            if !prekryv.is_empty() || nahraj {
                match prekryv_s(u, &prekryv, nahraj) {
                    Ok(n) => s.prekryv = Some(n),
                    Err(e) => chyby.push(format!("prekryv_{}", e.kind())),
                }
            }
            if !domov.is_empty() {
                match u.citaj_domov().and_then(|mut d| {
                    if nastav_domov(&mut d, &domov) { u.zapis_domov(&d).map(|_| true) } else { Ok(false) }
                }) {
                    Ok(true) => {
                        s.akcie.insert(Akcia::RestartDomova);
                    }
                    Ok(false) => {}
                    Err(e) => chyby.push(format!("domov_{}", e.kind())),
                }
            }
        }
        MenoPrikazu::ResetNastaveni => {
            match u.zapis(SUBOR_SPRAVY, None) {
                Ok(()) => s.prekryv = Some(BTreeMap::new()),
                Err(e) => chyby.push(format!("prekryv_{}", e.kind())),
            }
            match u.citaj_domov().and_then(|d| u.zapis_domov(&reset_domova(&d))) {
                Ok(()) => {
                    s.akcie.insert(Akcia::RestartDomova);
                }
                Err(e) => chyby.push(format!("domov_{}", e.kind())),
            }
        }
        MenoPrikazu::RestartDomova => {
            if pr.film() {
                odloz(s, ohlasene, p, "beží film");
                return None;
            }
            s.akcie.insert(Akcia::RestartDomova);
        }
        MenoPrikazu::RestartKrabicky => {
            if pr.film() || !pr.okno_restartu() {
                odloz(s, ohlasene, p, "film alebo nie je okno nečinnosti");
                return None;
            }
            s.akcie.insert(Akcia::RestartKrabicky);
        }
        MenoPrikazu::OdosliHlasenieTeraz => {
            s.akcie.insert(Akcia::HlasenieTeraz);
        }
    }
    Some(if chyby.is_empty() { "ok".into() } else { format!("chyba_{}", chyby.join("_")) })
}

/// Nový prekryv: `nahraj` = len hodnoty príkazu, inak uložený prekryv doplnený o ne. Prázdny prekryv = súbor sa zmaže.
fn prekryv_s(
    u: &impl Ulozisko,
    h: &BTreeMap<String, String>,
    nahraj: bool,
) -> io::Result<BTreeMap<String, String>> {
    let mut n = if nahraj {
        BTreeMap::new()
    } else {
        u.citaj(SUBOR_SPRAVY)?.map(|t| sp::prekryv_z_textu(&t)).unwrap_or_default()
    };
    n.extend(h.iter().map(|(k, v)| (k.clone(), v.clone())));
    let text = sp::prekryv_do_textu(&n);
    u.zapis(SUBOR_SPRAVY, (!n.is_empty()).then_some(text.as_str()))?;
    Ok(n)
}

/// Úložisko v obyčajných priečinkoch (skúšky; `data` = priečinok hlásení, `domov` = priečinok `DOMOV/`).
#[cfg_attr(not(test), allow(dead_code))]
pub struct UloziskoPriecinok {
    pub data: PathBuf,
    pub domov: crate::s3::Priecinok,
}

impl Ulozisko for UloziskoPriecinok {
    fn citaj(&self, meno: &str) -> io::Result<Option<String>> {
        citaj_subor(&self.data.join(meno))
    }

    fn zapis(&self, meno: &str, obsah: Option<&str>) -> io::Result<()> {
        std::fs::create_dir_all(&self.data)?;
        zapis_subor(&self.data, meno, obsah)
    }

    fn citaj_domov(&self) -> io::Result<UlozeneNastavenia> {
        nt::citaj(&self.domov)
    }

    fn zapis_domov(&self, n: &UlozeneNastavenia) -> io::Result<()> {
        nt::uloz(&self.domov, n)
    }
}

fn citaj_subor(c: &Path) -> io::Result<Option<String>> {
    match std::fs::read_to_string(c) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn zapis_subor(priecinok: &Path, meno: &str, obsah: Option<&str>) -> io::Result<()> {
    match obsah {
        Some(t) => crate::nastavenia_oddiel::zapis_atomicky(priecinok, meno, t.as_bytes()),
        None => match std::fs::remove_file(priecinok.join(meno)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Úložisko na karte spúšťacieho disku (2. oddiel – pripojí sa len na čas čítania alebo zápisu; nikdy dva naraz).
#[cfg(target_pointer_width = "64")]
struct UloziskoKarty {
    disk: String,
}

#[cfg(target_pointer_width = "64")]
impl UloziskoKarty {
    fn karta(&self) -> io::Result<crate::s3::OddielKarty> {
        let k = crate::s3::OddielKarty::spustacieho_disku(&self.disk)?;
        if !k.ma_datovy() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "karta nemá 2. oddiel"));
        }
        Ok(k)
    }
}

#[cfg(target_pointer_width = "64")]
impl Ulozisko for UloziskoKarty {
    fn citaj(&self, meno: &str) -> io::Result<Option<String>> {
        let o = self.karta()?.otvor_na_datovom_citanie(crate::hlasenia_von::PRIECINOK)?;
        citaj_subor(&o.priecinok().join(meno))
    }

    fn zapis(&self, meno: &str, obsah: Option<&str>) -> io::Result<()> {
        let o = self.karta()?.otvor_na_datovom(crate::hlasenia_von::PRIECINOK)?;
        zapis_subor(o.priecinok(), meno, obsah)
    }

    fn citaj_domov(&self) -> io::Result<UlozeneNastavenia> {
        nt::citaj(&crate::pocasie_domova::KartaDomova(self.karta()?))
    }

    fn zapis_domov(&self, n: &UlozeneNastavenia) -> io::Result<()> {
        nt::uloz(&crate::pocasie_domova::KartaDomova(self.karta()?), n)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// zapojenie do správcu (PID 1)
// ---------------------------------------------------------------------------------------------------------------

struct Globalny {
    disk: String,
    /// vybavené príkazy (`None` = ešte sa nepodarilo prečítať z karty – nič sa nevykoná)
    vykonane: Option<Vykonane>,
    cakajuce: Vec<Prikaz>,
    ohlasene: BTreeSet<u64>,
    /// posledná chyba podpisu (ohlási sa len zmena)
    chyba_stavu: Option<String>,
}

static STAV: Mutex<Option<Globalny>> = Mutex::new(None);
/// Žiadosť o reštart Domova pre hlavnú slučku ([`vezmi_restart_domova`]).
static RESTART_DOMOVA: AtomicBool = AtomicBool::new(false);

fn zamkni() -> std::sync::MutexGuard<'static, Option<Globalny>> {
    STAV.lock().unwrap_or_else(|e| e.into_inner())
}

struct ProstredieKlica;

impl Prostredie for ProstredieKlica {
    fn film(&self) -> bool {
        crate::hlasenia_von::film_bezi()
    }

    fn okno_restartu(&self) -> bool {
        crate::aktualizacia_pouzivatel::okno_restartu()
    }
}

/// **Zapne vzdialenú správu** (len PID 1 v režime používateľa): prečíta vybavené príkazy a prekryv z 2. oddielu,
/// prekryv zapíše do [`PREKRYV_RUN`] a pravidiel hlásení a vráti ho (správca ho uplatní na nastavenie zo SKLENIK.TXT).
#[cfg(target_pointer_width = "64")]
pub fn zapni(pouzivatel: bool, disk: Option<String>) -> BTreeMap<String, String> {
    let (true, Some(disk)) = (pouzivatel, disk) else { return BTreeMap::new() };
    let u = UloziskoKarty { disk: disk.clone() };
    let vykonane = match u.citaj(SUBOR_PRIKAZOV) {
        Ok(t) => Some(t.map(|t| Vykonane::z_textu(&t)).unwrap_or_default()),
        Err(e) => {
            crate::linux::hlas(&format!(
                "SPRAVA_PRIKAZ vybavené príkazy sa nedajú prečítať ({e}) – skúsi neskôr"
            ));
            None
        }
    };
    let prekryv = u.citaj(SUBOR_SPRAVY).ok().flatten().map(|t| sp::prekryv_z_textu(&t)).unwrap_or_default();
    *zamkni() =
        Some(Globalny { disk, vykonane, cakajuce: Vec::new(), ohlasene: BTreeSet::new(), chyba_stavu: None });
    pouzi_prekryv(&prekryv);
    if !prekryv.is_empty() {
        crate::linux::hlas(&format!(
            "vzdialená správa (H363): prekryv nastavení {}",
            prekryv.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")
        ));
    }
    prekryv
}

#[cfg(not(target_pointer_width = "64"))]
pub fn zapni(_pouzivatel: bool, _disk: Option<String>) -> BTreeMap<String, String> {
    BTreeMap::new()
}

/// Prekryv do `/run` (Domov, prehrávač) a do pravidiel hlásení H360.
fn pouzi_prekryv(p: &BTreeMap<String, String>) {
    let r = if p.is_empty() {
        match std::fs::remove_file(PREKRYV_RUN) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        Path::new(PREKRYV_RUN)
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(PREKRYV_RUN, sp::prekryv_do_textu(p)))
    };
    if let Err(e) = r {
        crate::linux::hlas(&format!("vzdialená správa (H363): prekryv do {PREKRYV_RUN} zlyhal ({e})"));
    }
    crate::hlasenia_von::prekryv_hlaseni(p);
}

/// **Príkazy zo stiahnutého stavu kanála** (volá klient kanála H350 po každej kontrole, aj bez novej verzie).
pub fn zo_stavu_kanala(stav: &[u8], podpis: Option<&str>) {
    if zamkni().is_none() {
        return;
    }
    match sp::prikazy_zo_stavu(stav, podpis, sklenik_korene::kanal::VEREJNY_KLUC) {
        Ok((prikazy, chyby)) => {
            for c in chyby {
                crate::linux::hlas(&format!("SPRAVA_PRIKAZ ODMIETNUTÝ riadok – {c} (H363)"));
            }
            if let Some(g) = zamkni().as_mut() {
                g.chyba_stavu = None;
                // nové príkazy nahradia čakajúce (stav kanála je úplný)
                g.cakajuce = prikazy;
            }
            krok();
        }
        Err(e) => {
            let nova =
                zamkni().as_mut().is_some_and(|g| g.chyba_stavu.replace(e.clone()).as_ref() != Some(&e));
            // stav bez príkazov s pokazeným podpisom ohlási už klient kanála – tu len zmena
            if nova && !sp::prikazy_z_textu(&String::from_utf8_lossy(stav)).0.is_empty() {
                crate::linux::hlas(&format!("SPRAVA_PRIKAZ ODMIETNUTÉ všetky príkazy – {e} (H363)"));
            }
        }
    }
}

/// Krok (vlákno hlásení raz za minútu a po stiahnutí stavu): čakajúce príkazy (film, nečinnosť, hodiny).
pub fn krok() {
    #[cfg(target_pointer_width = "64")]
    {
        let Some((disk, prikazy)) = zamkni()
            .as_ref()
            .filter(|g| !g.cakajuce.is_empty())
            .map(|g| (g.disk.clone(), g.cakajuce.clone()))
        else {
            return;
        };
        let pseudonym = crate::cierna_skrinka::snimka().map(|s| s.pseudonym).unwrap_or_default();
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let u = UloziskoKarty { disk };
        // vybavené z karty (prvý raz alebo po chybe); bez nich sa nič nevykoná
        let chybaju = zamkni().as_ref().is_some_and(|g| g.vykonane.is_none());
        if chybaju {
            match u.citaj(SUBOR_PRIKAZOV) {
                Ok(t) => {
                    if let Some(g) = zamkni().as_mut() {
                        g.vykonane = Some(t.map(|t| Vykonane::z_textu(&t)).unwrap_or_default());
                    }
                }
                Err(_) => return,
            }
        }
        let (mut vykonane, mut ohlasene) = {
            let g = zamkni();
            let Some(g) = g.as_ref() else { return };
            (g.vykonane.clone().unwrap_or_default(), g.ohlasene.clone())
        };
        let s = spracuj(&prikazy, &pseudonym, teraz, &mut vykonane, &mut ohlasene, &u, &ProstredieKlica);
        if let Some(g) = zamkni().as_mut() {
            g.vykonane = Some(vykonane);
            g.ohlasene = ohlasene;
            g.cakajuce = s.cakajuce;
        }
        for r in &s.riadky {
            crate::linux::hlas(r);
        }
        if let Some(p) = &s.prekryv {
            pouzi_prekryv(p);
        }
        for a in s.akcie {
            match a {
                Akcia::HlasenieTeraz => crate::hlasenia_von::vynut_suhrn(),
                Akcia::RestartDomova => RESTART_DOMOVA.store(true, Ordering::SeqCst),
                Akcia::RestartKrabicky => {
                    crate::cierna_skrinka::zapis_hned();
                    crate::aktualizacia::riadeny_restart("vzdialená správa (H363) – príkaz restart_krabicky");
                }
            }
        }
    }
}

/// Hlavná slučka: treba reštartovať Domov (príkaz alebo nové voľby Domova)? Raz.
pub fn vezmi_restart_domova() -> bool {
    RESTART_DOMOVA.swap(false, Ordering::SeqCst)
}

/// Hlavná slučka: Domov sa teraz reštartovať nedá (film, hybrid, meranie) – žiadosť ostáva na ďalšie kolo.
pub fn restart_domova_neskor() {
    RESTART_DOMOVA.store(true, Ordering::SeqCst);
}

/// Riadky výsledkov príkazov vybavených od `od` (sekundy od 1970) do súhrnu H360.
pub fn na_hlasenie(od: u64) -> Vec<String> {
    zamkni().as_ref().and_then(|g| g.vykonane.as_ref()).map(|v| v.na_hlasenie(od)).unwrap_or_default()
}

#[cfg(test)]
mod skusky {
    use super::*;
    use sklenik_karta::NastavenieZariadenia;

    const P: &str = "0123456789abcdef";
    const T: u64 = 1_797_900_000;

    struct Pr {
        film: bool,
        okno: bool,
    }

    impl Prostredie for Pr {
        fn film(&self) -> bool {
            self.film
        }

        fn okno_restartu(&self) -> bool {
            self.okno
        }
    }

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h363-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn ulozisko(meno: &str) -> UloziskoPriecinok {
        let d = docasny(meno);
        UloziskoPriecinok { data: d.join("HLASENIA"), domov: crate::s3::Priecinok(d.join("DOMOV")) }
    }

    fn prikaz(pre: &str, meno: &str, hodnoty: &str, id: u64) -> Prikaz {
        let h = if hodnoty.is_empty() { String::new() } else { format!(" {hodnoty}") };
        Prikaz::z_riadku(&format!("pre {pre} prikaz {meno}{h} id={id} plati_do={}", T + 3600)).unwrap()
    }

    /// **H363:** `reset_nastaveni` vráti voľby Domova a prekryv na predvolené, **nezmaže** súhlas s hláseniami,
    /// obec (slot počasia), párovanie S3, IPTV ani nastavenia hlásení H360.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h363_reset_nezmaze_chranene() {
        let u = ulozisko("reset");
        let domov = crate::s3::MiestoS3::otvor(&u.domov).unwrap();
        // chránené údaje v iných slotoch a súboroch
        let chranene: [(&Path, &str, &[u8]); 4] = [
            (domov.priecinok(), "pocasie-1", b"obec=Trnava sirka=48.4 dlzka=17.6\n"),
            (domov.priecinok(), "verejne-parovanie-1", b"PAROVANIE S3\n"),
            (domov.priecinok(), "iptv.m3u", b"#EXTM3U\n"),
            (
                &u.data,
                crate::hlasenia_von::SUBOR_NASTAVENI,
                b"nastavenia_cas=1\nnastav hlasenia_suhrn_dni=3\n",
            ),
        ];
        std::fs::create_dir_all(&u.data).unwrap();
        for (d, m, b) in &chranene {
            std::fs::write(d.join(m), b).unwrap();
        }
        let mut n = UlozeneNastavenia {
            hlasenia_von: Some(true),
            s3_po_starte: Some(true),
            vystup_zvuku: Some("vc4hdmi0".into()),
            ..Default::default()
        };
        n.setric = Some(nt::setric_pouzivatela(true));
        nt::uloz(&u.domov, &n).unwrap();
        u.zapis(SUBOR_SPRAVY, Some("zhasni_min=5\n")).unwrap();
        let (mut v, mut o) = (Vykonane::default(), BTreeSet::new());
        let s = spracuj(
            &[prikaz(P, "reset_nastaveni", "", 1)],
            P,
            T,
            &mut v,
            &mut o,
            &u,
            &Pr { film: false, okno: false },
        );
        assert_eq!(s.riadky, ["SPRAVA_PRIKAZ id=1 prikaz=reset_nastaveni vysledok=ok (H363)"]);
        assert_eq!(s.akcie, BTreeSet::from([Akcia::RestartDomova]));
        assert_eq!(s.prekryv, Some(BTreeMap::new()));
        let po = nt::citaj(&u.domov).unwrap();
        assert_eq!(po, UlozeneNastavenia { hlasenia_von: Some(true), ..Default::default() }, "súhlas ostáva");
        assert_eq!(u.citaj(SUBOR_SPRAVY).unwrap(), None, "prekryv zmazaný");
        for (d, m, b) in &chranene {
            assert_eq!(std::fs::read(d.join(m)).unwrap(), *b, "{m} nezmenený");
        }
        // súhlas „nie“ na TV tiež ostáva (reset ho nezapne ani nezmaže)
        let nie = UlozeneNastavenia { hlasenia_von: Some(false), ..n.clone() };
        assert_eq!(reset_domova(&nie).hlasenia_von, Some(false));
        // vybavené na karte – druhé spracovanie nič
        let v2 = Vykonane::z_textu(&u.citaj(SUBOR_PRIKAZOV).unwrap().unwrap());
        assert!(v2.bol(1));
        let mut v2 = v2;
        let s2 = spracuj(
            &[prikaz(P, "reset_nastaveni", "", 1)],
            P,
            T + 60,
            &mut v2,
            &mut o,
            &u,
            &Pr { film: false, okno: false },
        );
        assert_eq!(s2, Spracovanie::default());
    }

    /// **H363:** reštart Domova ani krabičky nie počas filmu; krabička len v okne nečinnosti; po filme sa vykoná;
    /// riadok „počká“ len raz; reštart krabičky sa nevykoná, keď sa výsledok nedá zapísať.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h363_restart_nie_pocas_filmu() {
        let u = ulozisko("restart");
        let prikazy = [prikaz(P, "restart_domova", "", 1), prikaz("*", "restart_krabicky", "", 2)];
        let (mut v, mut o) = (Vykonane::default(), BTreeSet::new());
        let film = Pr { film: true, okno: true };
        let s = spracuj(&prikazy, P, T, &mut v, &mut o, &u, &film);
        assert!(s.akcie.is_empty(), "počas filmu nič");
        assert_eq!(s.cakajuce, prikazy);
        assert_eq!(s.riadky.len(), 2);
        assert!(s.riadky.iter().all(|r| r.contains("počká")), "{:?}", s.riadky);
        let s = spracuj(&prikazy, P, T + 60, &mut v, &mut o, &u, &film);
        assert!(s.riadky.is_empty() && s.cakajuce.len() == 2, "riadok „počká“ len raz");
        // po filme: Domov áno, krabička ešte nie (nie je okno nečinnosti)
        let s = spracuj(&prikazy, P, T + 120, &mut v, &mut o, &u, &Pr { film: false, okno: false });
        assert_eq!(s.akcie, BTreeSet::from([Akcia::RestartDomova]));
        assert_eq!(s.cakajuce, prikazy[1..]);
        assert!(v.bol(1) && !v.bol(2));
        // okno nečinnosti – krabička; výsledok je na karte pred reštartom
        let s = spracuj(&prikazy, P, T + 180, &mut v, &mut o, &u, &Pr { film: false, okno: true });
        assert_eq!(s.akcie, BTreeSet::from([Akcia::RestartKrabicky]));
        assert!(Vykonane::z_textu(&u.citaj(SUBOR_PRIKAZOV).unwrap().unwrap()).bol(2));
        assert_eq!(
            v.na_hlasenie(T + 120),
            ["prikaz id=1 meno=restart_domova vysledok=ok", "prikaz id=2 meno=restart_krabicky vysledok=ok"]
        );
        // po platnosti už nie – „vypršal“
        let mut v = Vykonane::default();
        let s = spracuj(&prikazy[1..], P, T + 3601, &mut v, &mut o, &u, &Pr { film: false, okno: true });
        assert!(s.akcie.is_empty() && s.riadky[0].contains("vysledok=vyprsal"), "{:?}", s.riadky);
        // úložisko sa nedá zapísať → reštart krabičky sa nevykoná
        let zle =
            UloziskoPriecinok { data: PathBuf::from("/proc/orchidea-h363-nie"), domov: u.domov.clone() };
        let mut v = Vykonane::default();
        let s = spracuj(&prikazy[1..], P, T, &mut v, &mut o, &zle, &Pr { film: false, okno: true });
        assert!(s.akcie.is_empty(), "{:?}", s.riadky);
        assert!(s.riadky.iter().any(|r| r.contains("NEVYKONANÝ")));
        assert_eq!(v.zaznamy[&2].vysledok, "chyba_zapisu");
    }

    /// **H363:** `nastav` a `nahraj_nastavenia` – kľúče Domova do volieb Domova (a reštart Domova), ostatné do
    /// prekryvu; prekryv sa uplatní na SKLENIK.TXT len v obraze u používateľa; adresovanie inej krabičke nič.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h363_nastav_a_nahraj() {
        let u = ulozisko("nastav");
        let pr = Pr { film: true, okno: false };
        let (mut v, mut o) = (Vykonane::default(), BTreeSet::new());
        let iny = prikaz("fedcba9876543210", "nastav", "zhasni_min=1", 1);
        let n1 = prikaz(P, "nastav", "zhasni_min=5 setric_po_min=15 hlasenia_suhrn_dni=2", 2);
        let s = spracuj(&[iny, n1], P, T, &mut v, &mut o, &u, &pr);
        assert_eq!(s.riadky, ["SPRAVA_PRIKAZ id=2 prikaz=nastav vysledok=ok (H363)"], "iná krabička nič");
        assert_eq!(
            s.akcie,
            BTreeSet::from([Akcia::RestartDomova]),
            "nastavenia aj počas filmu, reštart počká"
        );
        let p = s.prekryv.unwrap();
        assert_eq!(p.keys().collect::<Vec<_>>(), ["hlasenia_suhrn_dni", "zhasni_min"]);
        assert_eq!(nt::citaj(&u.domov).unwrap().setric.unwrap().po_min, 15);
        // ďalší nastav doplní prekryv; tie isté voľby Domova → bez reštartu
        let n2 = prikaz(P, "nastav", "siet_rychlost=100 setric_po_min=15", 3);
        let s = spracuj(&[n2], P, T, &mut v, &mut o, &u, &pr);
        assert!(s.akcie.is_empty());
        assert_eq!(s.prekryv.unwrap().len(), 3);
        // nahraj nahradí celý prekryv
        let n3 = prikaz(P, "nahraj_nastavenia", "obnova_filmu=50 s3_po_starte=ano", 4);
        let s = spracuj(&[n3], P, T, &mut v, &mut o, &u, &pr);
        let p = s.prekryv.unwrap();
        assert_eq!(p.into_iter().collect::<Vec<_>>(), [("obnova_filmu".into(), "50".into())]);
        assert_eq!(nt::citaj(&u.domov).unwrap().s3_po_starte, Some(true));
        assert_eq!(sp::prekryv_z_textu(&u.citaj(SUBOR_SPRAVY).unwrap().unwrap()).len(), 1);
        // prekryv na SKLENIK.TXT – len rezim=pouzivatel
        let mut p = BTreeMap::new();
        for (k, h) in [("zhasni_min", "5"), ("vypni_min", "0"), ("obnova_filmu", "60")] {
            p.insert(k.to_string(), h.to_string());
        }
        p.insert("zvuk_bez_restartu".into(), "nie".into());
        p.insert("siet_rychlost".into(), "auto".into());
        p.insert("hlasenia_suhrn_dni".into(), "2".into());
        let mut vlastnik = NastavenieZariadenia { zhasni_min: Some(3), ..Default::default() };
        assert!(
            uplatni(&mut vlastnik, &p).is_empty() && vlastnik.zhasni_min == Some(3),
            "krabička vlastníka nie"
        );
        let mut n = NastavenieZariadenia::z_textu("rezim=pouzivatel\nzhasni=3\nsiet_rychlost=100\n").0;
        assert!(n.pouzivatel);
        assert_eq!(uplatni(&mut n, &p).len(), 5, "hlásenia nie sú v SKLENIK.TXT");
        assert_eq!((n.zhasni_min, n.vypni_min, n.siet_rychlost), (Some(5), Some(0), None));
        assert_eq!(n.obnova_filmu, Some(sklenik_karta::ObnovaFilmu::Hz60));
        assert!(!n.novinka("zvuk_bez_restartu"));
        p.insert("zvuk_bez_restartu".into(), "ano".into());
        uplatni(&mut n, &p);
        assert!(n.novinka("zvuk_bez_restartu"));
        // kópia v /run (tu dočasný súbor)
        let d = docasny("run");
        std::fs::write(d.join("p.txt"), sp::prekryv_do_textu(&p)).unwrap();
        assert_eq!(prekryv_z(&d.join("p.txt")), p);
        assert!(prekryv_z(&d.join("nie.txt")).is_empty());
        // voľby šetriča „Zapnúť po“ sú presne voľby obrazovky
        let (druh, _) = sp::povoleny_kluc("setric_po_min").unwrap();
        let sklenik_korene::kanal::DruhNastavenia::Volba(m) = druh else { panic!("{druh:?}") };
        let obrazovka: Vec<String> =
            orchidea_tv::nastavenia::SETRIC_PO_MIN.iter().map(|x| x.to_string()).collect();
        assert_eq!(m, obrazovka);
    }
}
