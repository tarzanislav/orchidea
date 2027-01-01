//! H17 (5. 12. 2026): **služba sledovania pozretého – strana správcu systému (KLÍČ)** pre klient `lyra-pozrete`.
//! Pre obsah **mimo servera S3** (súbory z karty a USB, IPTV a Xtream VOD) hlási LÝRA službe start, pauzu a stop
//! s percentami; obsah zo S3 sleduje server S3 sám. Osobný token si vlastník vytvorí na stránke služby a zadá ho
//! **v okne zberača na PC** – zberač ho prenesie na krabičky (protokol [`sklenik_korene::sledovanie`]).
//!
//! ```text
//! zberač ──(sledovanie, verzia_sledovania=N)── proces 1 ──▶ /run/sklenik/sledovanie/nastavenie.txt (pamäť, 0600)
//!                                                                     │ raz za minútu sa pozrie
//! hostiteľ prehrávača (F/D): nahlas(Titul, Akcia, %) ──▶ vlákno „sledovanie“ v procese `klic --tv`
//!                                    karta SLEDOVANIE/ (nastavenie, fronta) ◀──┘ └──▶ služba (jedna požiadavka naraz)
//! ```
//!
//! - **Proces 1** ([`po_odpovedi_zberaca`]): po odpovedi zberača (krabička sa ho pýta každú minútu, keď je nečinná)
//!   sa najviac raz za 15 min spýta na nastavenie so svojou verziou; zberač pošle celé nastavenie len pri vyššej
//!   verzii. Prijaté zapíše do súboru v pamäti ([`PRIJATE`], priečinok 0700, súbor 0600) – na kartu nepíše (kartu
//!   pre `SLEDOVANIE/` pripája proces TV, rovnaký bod ako `S3/`, `IPTV/` a `DOMOV/`).
//! - **Proces TV** ([`spusti_v_tv`], vlákno [`Sledovanie`]): nastavenie uloží na kartu do priečinka `SLEDOVANIE/`
//!   **dva sloty s poradovým číslom a CRC-32** (spôsob R429 – [`crate::s3::zapis_slot`]; oddiel pripojený len na čas
//!   zápisu, súbory 0600). Platí len vyššia verzia. **Odobratie** zapíše „odobraté“ do oboch slotov (token zmizne
//!   z oboch súborov), vyprázdni frontu a nič sa už neposiela. Bez nastavenia sa hlásenia ani neukladajú.
//! - **Fronta hlásení na karte** ([`FrontaNaKarte`] – `lyra_pozrete::TrvalaFronta`, slot `fronta`, najviac
//!   [`NAJVIAC_VO_FRONTE`]): keď sieť alebo služba nejde, hlásenie čaká a odošle sa neskôr v poradí (pravidlá
//!   nahradenia `lyra-pozrete`). **Odosiela sa len s časom zo siete** (krabička nemá hodiny s batériou – R435) a
//!   jedna požiadavka naraz; po chybe odstup 1 → 2 → 4 … 30 min, pri 429 podľa `Retry-After`, pri neplatnom tokene
//!   hodina (čaká sa na nový token z PC).
//! - **Rozpoznanie titulu** ([`Titul`]): `tmdb_id` (IPTV, Xtream VOD), značky v mene súboru (`{tmdb-603}`), inak
//!   meno súboru → hľadanie v katalógu služby a **len jednoznačná zhoda** (názov a rok); domáce video bez roku a dielu
//!   sa nehlási.
//!
//! **H64 – kľúč TMDB** (7. 12. 2026): nastavenie môže niesť aj kľúč TMDB vlastníka ([`Nastavenie::tmdb`] – zadá ho
//! v tom istom okne zberača). Vlákno sledovania ho po štarte a po každom novom nastavení **sprístupní procesu TV**
//! v pamäti ([`kluc_tmdb`] – služba plagátov, výber plagátu podľa jazyka); na kartu ide len v slotoch nastavenia
//! (ako token). Nikdy do záznamu, zberača ani `Debug`.
//!
//! **H68 – zadanie v krabičke** (7. 12. 2026, bez zberača): kľúč TMDB a službu sledovania zadá používateľ aj v krabičke
//! – ovládačom v Nastaveniach, zo stránky v domácej sieti alebo súborom `API-TOKENY.TXT` na 1. oddiele karty
//! ([`crate::api_tokeny`]). Zmena ide do vlákna sledovania ([`zmen_v_krabicke`]) – jediný vlastník nastavenia
//! v procese TV: uloží ho na kartu (sloty `SLEDOVANIE/`), sprístupní procesu TV a do záznamu dá len „kľúč TMDB zadaný
//! v krabičke“ / „nastavenie služby sledovania zadané v krabičke“. Nastavenie od zberača sa so zadaným v krabičke
//! **spája po častiach – novšia zmena časti vyhrá** ([`Nastavenie::zluc`]); proces 1 ďalej hlási zberaču verziu
//! prijatú od zberača, takže zberač posiela len pri vyššej verzii ako doteraz. Meno služby na obrazovku je z karty
//! (`SLEDOVANIE/APLIKACIA.TXT`, riadok `meno=` – [`meno_sluzby`]), v kóde nie je.
//!
//! **Súkromie:** token ani adresa služby sa nikde nevypíšu (záznam, zberač, chyby, `Debug`) – nastavenie je
//! [`sklenik_korene::sledovanie::Nastavenie`] s `Debug` bez obsahu; tituly nejdú do záznamu ani do zberača, von ide
//! len súhrn číslami (`TrvalaFronta::suhrn`). Meno služby sa nepíše.

use std::collections::HashMap;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime};

use lyra_pozrete::{
    Akcia, Chyba, Ciel, Hlasenie, Identifikatory, Klient, Polozka, Rozpoznany, Strana, TrvalaFronta,
    UdalostFronty, UlozenieFronty, ZaznamFronty,
};
use orchidea_media::json::Json;
use sklenik_korene::sledovanie::{self as ks, Nastavenie, Prijate};
use sklenik_korene::zber::Sprava;

use crate::karta_pripojenie::dalsi_pokus;
use crate::s3::{MiestoS3, OddielKarty, Otvorene};

/// Priečinok na oddiele karty (vedľa `S3/`, `IPTV/`, `DOMOV/`, `DOPLNKY/`).
pub const PRIECINOK: &str = "SLEDOVANIE";
/// Sloty nastavenia (`nastavenie-1`, `nastavenie-2`) a fronty (`fronta-1`, `fronta-2`).
const SLOT_NASTAVENIA: &str = "nastavenie";
const SLOT_FRONTY: &str = "fronta";
/// Nastavenie prijaté od zberača – proces 1 ho zapíše, proces TV prečíta (v pamäti, len root).
pub const PRIJATE: &str = "/run/sklenik/sledovanie/nastavenie.txt";
/// Pole žiadosti s verziou, ktorú krabička má (rovnaké ako v zberači – pole `verzia` je verzia KLÍČA).
pub const POLE_VERZIE: &str = "verzia_sledovania";
/// Najviac hlásení vo fronte na karte (zápis fronty sa musí zmestiť do slotu S3 – 64 KiB).
pub const NAJVIAC_VO_FRONTE: usize = 200;
/// Ako často sa proces 1 pýta zberača na nastavenie (zmena alebo odobratie príde najneskôr za tento čas).
const OTAZKA_KAZDYCH: Duration = Duration::from_secs(15 * 60);
/// Po chybe siete alebo zberača.
const OTAZKA_PO_CHYBE: Duration = Duration::from_secs(10 * 60);
/// Starší zberač žiadosť nepozná.
const OTAZKA_STARY_ZBERAC: Duration = Duration::from_secs(3600);
/// Odstup odosielania fronty po chybe: prvý a najdlhší.
const PRVY_ODSTUP: Duration = Duration::from_secs(60);
const NAJDLHSI_ODSTUP: Duration = Duration::from_secs(30 * 60);
/// Neplatný token: služba sa nepýta, kým nepríde nové nastavenie, najviac takto dlho.
const ODSTUP_NEPLATNY_TOKEN: Duration = Duration::from_secs(3600);
/// Klient sa vytvorí znova po hodine (čas v overovači `https://` – R435).
const KLIENT_PLATI: Duration = Duration::from_secs(3600);
/// Súhrn do záznamu (a zberaču) najviac raz za 10 min, keď sa zmenil.
const SUHRN_KAZDYCH: Duration = Duration::from_secs(600);
/// Pamäť rozpoznaných mien súborov (meno → cieľ).
const NAJVIAC_ROZPOZNANYCH: usize = 64;

// ---------------------------------------------------------------------------------------------------------------
// Nastavenie prijaté od zberača (proces 1 → proces TV)
// ---------------------------------------------------------------------------------------------------------------

/// Nastavenie v súbore `prijate`; žiadne alebo poškodené → `None`.
pub fn citaj_prijate(prijate: &Path) -> Option<Nastavenie> {
    Nastavenie::z_textu(&std::fs::read_to_string(prijate).ok()?).ok()
}

/// Zapíše prijaté nastavenie: priečinok 0700, nový súbor 0600, `fsync`, premenovanie (v pamäti atomické).
pub fn zapis_prijate(prijate: &Path, n: &Nastavenie) -> io::Result<()> {
    if let Some(d) = prijate.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?;
    }
    let novy = prijate.with_extension("novy");
    let _ = std::fs::remove_file(&novy);
    let r =
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&novy).and_then(|mut f| {
            f.write_all(n.do_textu().as_bytes())?;
            f.sync_all()
        });
    if let Err(e) = r.and_then(|_| std::fs::rename(&novy, prijate)) {
        let _ = std::fs::remove_file(&novy);
        return Err(e);
    }
    Ok(())
}

/// Žiadosť zberaču: identita krabičky + verzia nastavenia, ktorú krabička má.
pub fn ziadost_zberacu(identita: Sprava, mam: u64) -> Sprava {
    identita.s("ziadost", ks::ZIADOST).s(POLE_VERZIE, &mam.to_string())
}

/// Jedna otázka zberača (čistá logika – v prevádzke `poziadaj` = [`crate::zber::poziadaj`]): vráti čas do ďalšej
/// otázky a riadok do záznamu (len verzia a stav, nikdy adresa ani token).
pub fn opytaj_sa_zberaca(
    poziadaj: &mut dyn FnMut(Sprava) -> Result<Vec<u8>, String>,
    identita: Sprava,
    prijate: &Path,
) -> (Duration, Option<String>) {
    let mam = citaj_prijate(prijate).map_or(0, |n| n.verzia);
    match poziadaj(ziadost_zberacu(identita, mam)) {
        Ok(b) => match ks::rozober_odpoved(&b) {
            Ok(Prijate::Nove(n)) if n.verzia > mam => match zapis_prijate(prijate, &n) {
                Ok(()) => (
                    OTAZKA_KAZDYCH,
                    Some(format!("sledovanie pozretého: zberač poslal nastavenie ({})", n.popis())),
                ),
                Err(e) => (
                    OTAZKA_PO_CHYBE,
                    Some(format!("sledovanie pozretého: nastavenie sa nedá odovzdať ({:?})", e.kind())),
                ),
            },
            Ok(_) => (OTAZKA_KAZDYCH, None),
            Err(e) => (OTAZKA_PO_CHYBE, Some(format!("sledovanie pozretého: odpoveď zberača – {e}"))),
        },
        // starší zberač žiadosť nepozná (odpovie textom bez značky)
        Err(e) if e.contains(sklenik_korene::zber::BEZ_ZNACKY) => (OTAZKA_STARY_ZBERAC, None),
        Err(_) => (OTAZKA_PO_CHYBE, None),
    }
}

/// Čas ďalšej otázky procesu 1 a či otázka práve beží.
static DALSIA_OTAZKA: Mutex<Option<Instant>> = Mutex::new(None);
static OTAZKA_BEZI: AtomicBool = AtomicBool::new(false);

/// Proces 1: zberač odpovedal „ok“ (volá vlákno zberača) – ak je čas, spýta sa na nastavenie vo vlastnom vlákne
/// s najnižšou prioritou (sieť je práve zobudená, nič navyše sa nebudí).
pub fn po_odpovedi_zberaca() {
    if crate::posledna_sanca::zamkni(&DALSIA_OTAZKA).is_some_and(|t| Instant::now() < t)
        || OTAZKA_BEZI.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let vlakno = std::thread::Builder::new().name("sledovanie-zberac".into()).spawn(|| {
        let _ = crate::sys::nizka_priorita();
        let (dalej, riadok) =
            opytaj_sa_zberaca(&mut crate::zber::poziadaj, crate::zber::identita_spravy(), Path::new(PRIJATE));
        {
            let mut d = crate::posledna_sanca::zamkni(&DALSIA_OTAZKA);
            *d = Some(Instant::now() + dalej);
        }
        if let Some(t) = riadok {
            crate::linux::hlas(&t);
            crate::zber::hlasenie(&t);
        }
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    });
    if vlakno.is_err() {
        OTAZKA_BEZI.store(false, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Karta: nastavenie a fronta (dva sloty R429)
// ---------------------------------------------------------------------------------------------------------------

/// Miesto na karte – priečinok `SLEDOVANIE/` (oddiel pripojený len na čas čítania alebo zápisu, ako `S3/`); H76:
/// `ORCHIDEA/NASTAVENIA/SLEDOVANIE/` na 2. oddiele ([`crate::nastavenia_oddiel`]).
#[derive(Debug, Clone)]
pub struct KartaSledovania(pub OddielKarty);

impl MiestoS3 for KartaSledovania {
    fn otvor(&self) -> io::Result<Otvorene> {
        crate::nastavenia_oddiel::otvor(&self.0, PRIECINOK)
    }
}

/// Nastavenie na karte; žiadne alebo poškodené (oba sloty) → `None`.
pub fn nastavenie_na_karte(m: &impl MiestoS3) -> io::Result<Option<Nastavenie>> {
    let o = m.otvor()?;
    let Some(b) = crate::s3::citaj_slot(o.priecinok(), SLOT_NASTAVENIA)? else { return Ok(None) };
    Ok(String::from_utf8(b).ok().and_then(|t| Nastavenie::z_textu(&t).ok()))
}

/// Uloží nastavenie na kartu. Odobraté ide do **oboch** slotov – starý token nezostane ani v staršom slote; H68:
/// rovnako, keď sa oproti `predosle` odobral alebo zmenil kľúč TMDB či token (starý nezostane v staršom slote).
pub fn uloz_na_kartu(m: &impl MiestoS3, n: &Nastavenie, predosle: Option<&Nastavenie>) -> io::Result<()> {
    let o = m.otvor()?;
    let t = n.do_textu();
    crate::s3::zapis_slot(o.priecinok(), SLOT_NASTAVENIA, t.as_bytes())?;
    let stare_tajomstvo = predosle.is_some_and(|p| {
        (p.tmdb.is_some() && p.tmdb != n.tmdb) || (p.sluzba().is_some() && p.sluzba() != n.sluzba())
    });
    if n.sluzba().is_none() || stare_tajomstvo {
        crate::s3::zapis_slot(o.priecinok(), SLOT_NASTAVENIA, t.as_bytes())?;
    }
    Ok(())
}

/// **H68:** meno služby sledovania na obrazovku z karty – `SLEDOVANIE/APLIKACIA.TXT`, riadok `meno=` (ako meno
/// dlaždice S3 z `S3/APLIKACIA.TXT`); chýba = `None` (obrazovka napíše „Služba sledovania“).
/// H489: chyba = karta sa nedala otvoriť (nie „meno nie je“).
pub fn meno_z_karty(m: &impl MiestoS3) -> io::Result<Option<String>> {
    let o = m.otvor()?;
    let b = std::fs::read(o.priecinok().join(crate::s3::SUBOR_MENA_DLAZDICE)).ok();
    Ok(b.and_then(|b| crate::s3::meno_dlazdice(&String::from_utf8_lossy(&b))))
}

/// Zápis fronty (rovnaký tvar ako `lyra_pozrete::SuborFronty`).
fn fronta_json(z: &[ZaznamFronty]) -> String {
    Json::Objekt(vec![
        ("verzia".into(), Json::from(1u32)),
        ("zaznamy".into(), Json::Pole(z.iter().map(ZaznamFronty::json).collect())),
    ])
    .zapis()
}

/// Fronta hlásení na karte – `UlozenieFronty` pre `lyra_pozrete::TrvalaFronta` (slot `fronta`, spôsob R429:
/// výpadok počas zápisu nechá predošlú frontu celú). Identifikátory titulov sú súkromné – súbory 0600, nikdy do
/// záznamu.
#[derive(Debug, Clone)]
pub struct FrontaNaKarte<M: MiestoS3>(pub M);

impl<M: MiestoS3> UlozenieFronty for FrontaNaKarte<M> {
    fn nacitaj(&mut self) -> io::Result<Vec<ZaznamFronty>> {
        let o = self.0.otvor()?;
        let Some(b) = crate::s3::citaj_slot(o.priecinok(), SLOT_FRONTY)? else { return Ok(Vec::new()) };
        let j = lyra_pozrete::typy::rozober_json(&b)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "fronta na karte nie je JSON"))?;
        match j.kluc("zaznamy") {
            Some(Json::Pole(p)) => Ok(p.iter().filter_map(ZaznamFronty::z_json).collect()),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "fronta na karte bez záznamov")),
        }
    }

    fn uloz(&mut self, zaznamy: &[ZaznamFronty]) -> io::Result<()> {
        let o = self.0.otvor()?;
        crate::s3::zapis_slot(o.priecinok(), SLOT_FRONTY, fronta_json(zaznamy).as_bytes()).map(drop)
    }
}

/// Vyprázdni frontu na karte – prázdny zápis do oboch slotov (pri odobratí služby).
fn vyprazdni_frontu(m: &impl MiestoS3) -> io::Result<()> {
    let o = m.otvor()?;
    let t = fronta_json(&[]);
    crate::s3::zapis_slot(o.priecinok(), SLOT_FRONTY, t.as_bytes())?;
    crate::s3::zapis_slot(o.priecinok(), SLOT_FRONTY, t.as_bytes()).map(drop)
}

// ---------------------------------------------------------------------------------------------------------------
// Titul hlásenia – rozpoznanie
// ---------------------------------------------------------------------------------------------------------------

/// Titul hlásenia od hostiteľa prehrávača. `Debug` ho neukáže (tituly nejdú do záznamu).
#[derive(Clone, PartialEq, Eq)]
pub enum Titul {
    /// cieľ s identifikátormi (TMDb z IPTV/Xtream VOD, značka v mene súboru)
    Ciel(Ciel),
    /// meno súboru bez identifikátora – vlákno ho vyhľadá v katalógu (len jednoznačná zhoda)
    Subor(Rozpoznany),
}

impl std::fmt::Debug for Titul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Titul::Ciel(_) => "Titul(cieľ …)",
            Titul::Subor(_) => "Titul(súbor …)",
        })
    }
}

#[cfg_attr(not(test), allow(dead_code))] // zapojí hostiteľ prehrávača (F/D)
impl Titul {
    /// Z mena súboru (`Názov (2019).mkv`, `Názov.S01E02…`, `{tmdb-603}` …); nerozpoznateľné (domáce video,
    /// fotoaparát, balík sezóny) → `None` – nehlási sa.
    pub fn zo_suboru(meno: &str) -> Option<Titul> {
        let r = lyra_pozrete::rozpoznaj(meno)?;
        Some(match r.ciel() {
            Some(c) => Titul::Ciel(c),
            None => Titul::Subor(r),
        })
    }

    /// Film podľa `tmdb_id` (IPTV, Xtream VOD); nie číslo → `None`.
    pub fn film_tmdb(tmdb_id: &str) -> Option<Titul> {
        Identifikatory::tmdb_z_textu(tmdb_id).map(|i| Titul::Ciel(Ciel::Film(i)))
    }

    /// Diel seriálu podľa `tmdb_id` seriálu, sezóny a čísla dielu.
    pub fn diel_tmdb(tmdb_id_serialu: &str, sezona: u32, diel: u32) -> Option<Titul> {
        Identifikatory::tmdb_z_textu(tmdb_id_serialu)
            .map(|serial| Titul::Ciel(Ciel::Diel { serial, sezona, cislo: diel }))
    }
}

/// Názov na porovnanie: malé písmená, len písmená a číslice (diakritika ostáva – porovnáva sa s tým istým zápisom).
fn na_porovnanie(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Titul z katalógu: hľadanie podľa názvu a **len jednoznačná zhoda** názvu (aj pôvodného) a roku, ak je známy.
/// Nič alebo viac možností → `None` (nehlási sa).
pub fn vyhladaj_v_katalogu(k: &mut Klient, r: &Rozpoznany) -> Result<Option<Ciel>, Chyba> {
    let strana = Strana::prva(10);
    let polozky =
        if r.je_diel() { k.hladaj_serialy(&r.nazov, &strana)? } else { k.hladaj_filmy(&r.nazov, &strana)? };
    let hladany = na_porovnanie(&r.nazov);
    let sedi = |p: &&Polozka| {
        !p.ids.prazdne()
            && [p.nazov.as_deref(), p.povodny_nazov.as_deref()]
                .into_iter()
                .flatten()
                .any(|n| na_porovnanie(n) == hladany)
            && r.rok.is_none_or(|rok| p.rok == Some(u32::from(rok)))
    };
    let zhody: Vec<&Polozka> = polozky.iter().filter(sedi).collect();
    let [p] = zhody.as_slice() else { return Ok(None) };
    let ids = p.ids.clone();
    Ok(Some(match (r.sezona, r.diel) {
        (Some(sezona), Some(cislo)) => Ciel::Diel { serial: ids, sezona, cislo },
        (_, Some(_)) => return Ok(None),
        _ => Ciel::Film(ids),
    }))
}

// ---------------------------------------------------------------------------------------------------------------
// Vlákno odosielania (proces TV)
// ---------------------------------------------------------------------------------------------------------------

/// Vytvorí klienta pre adresu a token (v prevádzke [`klient_siete`], v skúškach skúšobná služba v pamäti).
pub type VytvorKlienta = Box<dyn FnMut(&str, &str) -> Result<Klient, Chyba> + Send>;
/// Čas zo siete (s od 1970) – `None`, kým ho hodiny nemajú (R435).
pub type CasSiete = Box<dyn Fn() -> Option<u64> + Send>;

/// Hlásenie od hostiteľa prehrávača.
#[derive(Debug)]
pub struct Prikaz {
    pub titul: Titul,
    pub akcia: Akcia,
    pub percenta: f64,
    /// čas udalosti (s od 1970, hodiny krabičky)
    pub cas: u64,
}

/// Jadro vlákna sledovania (čistá logika, skúšky bez vlákna): nastavenie, fronta, klient, odstup, súhrn.
pub struct Sledovanie<M: MiestoS3 + Clone> {
    miesto: M,
    /// **H489:** nastavenie z karty sa ešte neprečítalo (kedy skúsiť znova, koľký raz) – dovtedy sa na kartu nič
    /// nezapíše ani z nej nezmaže a `API-TOKENY.TXT` počká
    neprecitane: Option<(Instant, usize)>,
    prijate: PathBuf,
    /// (čas zmeny, dĺžka) súboru `prijate` pri poslednom čítaní
    prijate_znacka: Option<(Option<SystemTime>, u64)>,
    nastavenie: Option<Nastavenie>,
    klient: Option<(Klient, Instant)>,
    fronta: Option<TrvalaFronta>,
    vytvor: VytvorKlienta,
    cas_siete: CasSiete,
    hlas: Box<dyn FnMut(&str) + Send>,
    dalsi_pokus: Option<Instant>,
    odstup: Duration,
    rozpoznane: HashMap<String, Option<Ciel>>,
    bez_nastavenia: u64,
    nerozpoznane: u64,
    odmietnute: u64,
    /// posledný známy stav tokenu pre súhrn
    stav_tokenu: &'static str,
    posledny_suhrn: Option<(String, Instant)>,
    /// H64: kľúč TMDB z nastavenia sprístupniť procesu TV ([`kluc_tmdb`]) – len vlákno procesu TV, nie skúšky
    zverejni_tmdb: bool,
    /// H68: 1. oddiel karty so súborom `API-TOKENY.TXT` (prečíta sa raz pri štarte vlákna)
    subor_tokenov: Option<Box<dyn MiestoS3 + Send>>,
    /// H372: čakanie medzi pokusmi o prenos `API-TOKENY.TXT` (v skúškach bez spánku)
    cakaj: Box<dyn FnMut(Duration) + Send>,
}

/// **H372:** koľkokrát skúsiť prenos `API-TOKENY.TXT`, keď sa 1. oddiel nedá pripojiť (≈ 5 min spolu).
const POKUSY_TOKENOV: u32 = 60;
/// **H372:** odstup medzi pokusmi.
const ODSTUP_TOKENOV: Duration = Duration::from_secs(5);

impl<M: MiestoS3 + Clone + Send + 'static> std::fmt::Debug for Sledovanie<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sledovanie({})", self.text_suhrnu())
    }
}

impl<M: MiestoS3 + Clone + Send + 'static> Sledovanie<M> {
    /// Jadro: miesto na karte, súbor prijatý od procesu 1, klient, čas zo siete a riadky do záznamu.
    pub fn nove(
        miesto: M,
        prijate: PathBuf,
        vytvor: VytvorKlienta,
        cas_siete: CasSiete,
        hlas: Box<dyn FnMut(&str) + Send>,
    ) -> Self {
        Sledovanie {
            miesto,
            neprecitane: None,
            prijate,
            prijate_znacka: None,
            nastavenie: None,
            klient: None,
            fronta: None,
            vytvor,
            cas_siete,
            hlas,
            dalsi_pokus: None,
            odstup: PRVY_ODSTUP,
            rozpoznane: HashMap::new(),
            bez_nastavenia: 0,
            nerozpoznane: 0,
            odmietnute: 0,
            stav_tokenu: "",
            posledny_suhrn: None,
            zverejni_tmdb: false,
            subor_tokenov: None,
            cakaj: Box::new(std::thread::sleep),
        }
    }

    /// H372: vlastné čakanie medzi pokusmi o prenos súboru tokenov (skúšky).
    #[cfg(test)]
    pub fn s_cakanim(mut self, c: Box<dyn FnMut(Duration) + Send>) -> Self {
        self.cakaj = c;
        self
    }

    /// H68: pri štarte prečítať súbor `API-TOKENY.TXT` v koreni miesta `m` (1. oddiel karty) – [`crate::api_tokeny`].
    pub fn so_suborom_tokenov(mut self, m: Box<dyn MiestoS3 + Send>) -> Self {
        self.subor_tokenov = Some(m);
        self
    }

    /// H64: kľúč TMDB z nastavenia sa sprístupní procesu TV ([`kluc_tmdb`]) pri štarte a pri novom nastavení.
    pub fn so_zverejnenim_tmdb(mut self) -> Self {
        self.zverejni_tmdb = true;
        self
    }

    fn zverejni(&self) {
        // H489: kým sa karta neprečítala, „nie je“ sa nezverejní
        if self.zverejni_tmdb && (self.neprecitane.is_none() || self.nastavenie.is_some()) {
            nastav_zverejnene(self.nastavenie.clone());
        }
    }

    /// Štart vlákna: nastavenie z karty, potom prijaté od procesu 1 (spojí sa po častiach – H68). H68: meno služby
    /// z karty a raz súbor `API-TOKENY.TXT` (1. oddiel karty). **H489:** karta zaneprázdnená alebo nečitateľná →
    /// prečíta sa neskôr ([`Self::docitaj`]).
    pub fn start(&mut self) {
        match nastavenie_na_karte(&self.miesto) {
            Ok(n) => self.nastavenie = n,
            Err(e) => {
                (self.hlas)(&format!(
                    "sledovanie pozretého: karta sa nedá prečítať ({:?}) – skúsi sa znova, nič sa v nej nemení",
                    e.kind()
                ));
                self.neprecitane = Some((Instant::now() + dalsi_pokus(0), 1));
            }
        }
        if self.zverejni_tmdb
            && let Ok(meno) = meno_z_karty(&self.miesto)
        {
            *MENO_SLUZBY.lock().unwrap_or_else(|e| e.into_inner()) = Some(meno);
        }
        self.skontroluj_prijate();
        self.zverejni();
        self.prenes_subor_tokenov();
    }

    /// **H489:** nastavenie z karty, ktoré sa pri štarte nedalo prečítať. Čo medzitým prišlo od zberača, sa s ním
    /// spojí ako pri štarte (novšia zmena časti vyhrá). `true` = karta je prečítaná.
    fn docitaj(&mut self) -> bool {
        let Some((_, pokusov)) = self.neprecitane else { return true };
        let Ok(na_karte) = nastavenie_na_karte(&self.miesto) else {
            self.neprecitane = Some((Instant::now() + dalsi_pokus(pokusov), pokusov + 1));
            return false;
        };
        self.neprecitane = None;
        (self.hlas)(&format!(
            "sledovanie pozretého: karta prečítaná dodatočne (pokus {}){}",
            pokusov + 1,
            na_karte.as_ref().map(|n| format!(" – {}", n.popis())).unwrap_or_default()
        ));
        let zo_zberaca = std::mem::replace(&mut self.nastavenie, na_karte);
        self.klient = None;
        if let Some(n) = zo_zberaca {
            self.pouzi(n);
        }
        self.zverejni();
        self.prenes_subor_tokenov();
        true
    }

    /// H489: ďalší pokus o prečítanie karty, keď je naň čas.
    fn docitaj_ak_je_cas(&mut self) {
        if self.neprecitane.is_some_and(|(t, _)| Instant::now() >= t) {
            self.docitaj();
        }
    }

    /// H68, H372: raz súbor `API-TOKENY.TXT`. H489: až po prečítaní nastavenia z karty – súbor sa po prenose prepíše
    /// bez hodnôt, neuložené by sa stratili.
    fn prenes_subor_tokenov(&mut self) {
        if self.neprecitane.is_some() {
            return;
        }
        if let Some(m) = self.subor_tokenov.take() {
            // H372 (nález 22. 12.: súbor na kľúči X96 ostal nedotknutý, S3 bez adresy): 1. oddiel môže mať práve
            // pripojený iný proces KLÍČA len na čítanie (aktualizácia jadra H262, kontrola nosiča) – jadro potom
            // pripojenie na zápis odmietne (EBUSY) a prenos by sa v tomto behu už nikdy neskúsil. Znova po
            // `ODSTUP_TOKENOV`, najviac `POKUSY_TOKENOV`-krát (spolu ≈ 5 min); denník len prvý a posledný pokus.
            for pokus in 1..=POKUSY_TOKENOV {
                let cas = (self.cas_siete)();
                let zaznam = crate::api_tokeny::prenes_zo_suboru(m.as_ref(), cas, &mut |z| self.zmen(z));
                let znova = crate::api_tokeny::treba_skusit_znova(&zaznam) && pokus < POKUSY_TOKENOV;
                if pokus == 1 || !znova {
                    for r in &zaznam {
                        // H372: riadky S3_ADRESA / IPTV_ZDROJ / API_TOKENY (bez hodnôt) v tvare pre hľadanie
                        if r.starts_with("S3_ADRESA ")
                            || r.starts_with("IPTV_ZDROJ ")
                            || r.starts_with("API_TOKENY ")
                        {
                            (self.hlas)(&format!("{r} pokus={pokus}"));
                        } else {
                            (self.hlas)(&format!("API tokeny: {r}"));
                        }
                    }
                }
                if !znova {
                    break;
                }
                (self.cakaj)(ODSTUP_TOKENOV);
            }
        }
    }

    /// **H68:** zmena zadaná v krabičke (ovládač, stránka v sieti, súbor na karte): nová verzia, na kartu (pri
    /// odobratí oba sloty) a až potom do pamäte procesu TV. Do záznamu len popis zmeny ([`ks::Zmena::popis`]).
    pub fn zmen(&mut self, z: &ks::Zmena) -> Result<(), String> {
        if !self.docitaj() {
            return Err("karta sa nedá prečítať".into());
        }
        let teraz = (self.cas_siete)().unwrap_or(0);
        let n = Nastavenie::so_zmenou(self.nastavenie.as_ref(), z, teraz);
        if let Err(e) = uloz_na_kartu(&self.miesto, &n, self.nastavenie.as_ref()) {
            (self.hlas)(&format!(
                "sledovanie pozretého: {} – kartu sa nepodarilo zapísať ({:?})",
                z.popis(),
                e.kind()
            ));
            return Err(format!("karta sa nedá zapísať ({:?})", e.kind()));
        }
        (self.hlas)(&format!("sledovanie pozretého: {} ({}) – uložené na kartu", z.popis(), n.popis()));
        self.prevezmi(n);
        Ok(())
    }

    /// Nové nastavenie v pamäti: klient znova, odstup od nuly; bez služby fronta preč (aj na karte); zverejní sa.
    fn prevezmi(&mut self, n: Nastavenie) -> Option<String> {
        self.klient = None;
        self.dalsi_pokus = None;
        self.odstup = PRVY_ODSTUP;
        self.stav_tokenu = "";
        let mut t = None;
        if n.sluzba().is_none() && (self.nastavene() || self.fronta.is_some()) {
            let cakalo = self.fronta.as_ref().map_or(0, |f| f.fronta().dlzka());
            self.fronta = None;
            self.rozpoznane.clear();
            let vyprazdnena = self.neprecitane.is_none() && vyprazdni_frontu(&self.miesto).is_ok();
            t = Some(format!(
                ", čakajúce hlásenia zahodené ({cakalo}{})",
                if vyprazdnena { "" } else { ", fronta na karte ostáva" }
            ));
        }
        self.nastavenie = Some(n);
        self.zverejni();
        self.suhrn(true);
        t
    }

    /// Je služba nastavená (platné nastavenie s tokenom)?
    pub fn nastavene(&self) -> bool {
        self.nastavenie.as_ref().is_some_and(|n| n.sluzba().is_some())
    }

    /// Verzia platného nastavenia (0 = žiadne).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn verzia(&self) -> u64 {
        self.nastavenie.as_ref().map_or(0, |n| n.verzia)
    }

    /// Súbor od procesu 1 sa zmenil → prečíta ho a spojí so svojím (H68: po častiach, novšia zmena časti vyhrá).
    pub fn skontroluj_prijate(&mut self) {
        let znacka = std::fs::metadata(&self.prijate).ok().map(|m| (m.modified().ok(), m.len()));
        if znacka.is_none() || znacka == self.prijate_znacka {
            return;
        }
        self.prijate_znacka = znacka;
        if let Some(n) = citaj_prijate(&self.prijate) {
            self.pouzi(n);
        }
    }

    /// Nastavenie od zberača: **H68** spojí sa so svojím po častiach ([`Nastavenie::zluc`] – novšia zmena časti
    /// vyhrá; nič novšie = nič). Zmenené na kartu; odobraté → token preč z oboch slotov a fronta vyprázdnená.
    pub fn pouzi(&mut self, n: Nastavenie) {
        let n = match &self.nastavenie {
            Some(c) => c.zluc(&n),
            None => n,
        };
        if self.nastavenie.as_ref() == Some(&n) {
            return;
        }
        let mut t = format!("sledovanie pozretého: nastavenie {}", n.popis());
        // H489: nastavenie na karte ešte nepoznáme – platí len v pamäti, na kartu ho dá `docitaj` po spojení
        if self.neprecitane.is_some() {
            self.prevezmi(n);
            return (self.hlas)(&(t + " – karta sa ešte neprečítala, nič sa v nej nemení"));
        }
        let ulozene = uloz_na_kartu(&self.miesto, &n, self.nastavenie.as_ref());
        let bez_sluzby = n.sluzba().is_none();
        let zahodene = self.prevezmi(n);
        if bez_sluzby {
            t += &format!(
                " – token zmazaný{}{}",
                if ulozene.is_ok() {
                    " z karty"
                } else {
                    " (karta sa nedá zapísať – zmaže sa pri ďalšom štarte)"
                },
                zahodene.unwrap_or_default()
            );
        } else {
            t += if ulozene.is_ok() {
                " – uložené na kartu"
            } else {
                " – kartu sa nepodarilo zapísať"
            };
        }
        (self.hlas)(&t);
    }

    /// Klient pre platné nastavenie (nový po hodine – čas v overovači); bez času zo siete nič.
    fn klient(&mut self) -> Option<&mut Klient> {
        (self.cas_siete)()?;
        let (adresa, token) = self.nastavenie.as_ref()?.sluzba()?;
        if self.klient.as_ref().is_none_or(|(_, od)| od.elapsed() >= KLIENT_PLATI) {
            match (self.vytvor)(adresa, token) {
                Ok(k) => self.klient = Some((k, Instant::now())),
                Err(_) => {
                    self.stav_tokenu = "nastavenie sa nedá použiť";
                    return None;
                }
            }
        }
        self.klient.as_mut().map(|(k, _)| k)
    }

    /// Fronta na karte (otvorí sa pri prvom hlásení).
    fn fronta(&mut self) -> Option<&mut TrvalaFronta> {
        if self.fronta.is_none() {
            match TrvalaFronta::otvor(Box::new(FrontaNaKarte(self.miesto.clone())), NAJVIAC_VO_FRONTE) {
                Ok(f) => self.fronta = Some(f),
                Err(e) => {
                    (self.hlas)(&format!(
                        "sledovanie pozretého: fronta na karte sa nedá otvoriť ({:?})",
                        e.kind()
                    ));
                    return None;
                }
            }
        }
        self.fronta.as_mut()
    }

    /// Smie sa práve teraz posielať (odstup po chybe uplynul)?
    fn smie(&self, teraz: Instant) -> bool {
        self.dalsi_pokus.is_none_or(|t| teraz >= t)
    }

    /// Chyba služby alebo siete → odstup (podľa `Retry-After`, inak 1 → 2 → 4 … 30 min; neplatný token hodina).
    fn odstup_po(&mut self, e: &Chyba, teraz: Instant) {
        let d = if e.neprihlasene() || e.stav() == Some(403) {
            self.stav_tokenu = "token neplatný";
            ODSTUP_NEPLATNY_TOKEN
        } else if let Some(d) = e.opakovat_po() {
            self.stav_tokenu = "služba žiada odstup";
            d.max(Duration::from_secs(1))
        } else {
            self.stav_tokenu = "sieť alebo služba nejde";
            let d = self.odstup;
            self.odstup = (self.odstup * 2).min(NAJDLHSI_ODSTUP);
            d
        };
        self.dalsi_pokus = Some(teraz + d);
    }

    /// Cieľ titulu: priamo, alebo z katalógu (pamäť podľa mena súboru; chyba siete sa nepamätá).
    fn ciel(&mut self, titul: Titul) -> Option<Ciel> {
        let r = match titul {
            Titul::Ciel(c) => return Some(c),
            Titul::Subor(r) => r,
        };
        let kluc = format!("{}|{:?}|{:?}|{:?}", r.nazov, r.rok, r.sezona, r.diel);
        if let Some(c) = self.rozpoznane.get(&kluc) {
            return c.clone();
        }
        let vysledok = vyhladaj_v_katalogu(self.klient()?, &r);
        match vysledok {
            Ok(c) => {
                if self.rozpoznane.len() >= NAJVIAC_ROZPOZNANYCH {
                    self.rozpoznane.clear();
                }
                self.rozpoznane.insert(kluc, c.clone());
                c
            }
            Err(e) => {
                if e.docasna() || e.neprihlasene() {
                    self.odstup_po(&e, Instant::now());
                }
                None
            }
        }
    }

    /// Hlásenie od hostiteľa prehrávača. Bez nastavenia sa nič neuloží ani nepošle; nerozpoznaný titul tiež nie.
    /// S časom zo siete a bez odstupu sa hneď pošle (`Klient::nahlas` – pri chybe do fronty), inak do fronty.
    pub fn prikaz(&mut self, p: Prikaz, teraz_s: u64) {
        if !self.nastavene() {
            self.bez_nastavenia += 1;
            return;
        }
        let teraz = Instant::now();
        let ciel =
            if matches!(p.titul, Titul::Subor(_)) && !self.smie(teraz) { None } else { self.ciel(p.titul) };
        let Some(ciel) = ciel else {
            self.nerozpoznane += 1;
            self.suhrn(false);
            return;
        };
        let z = ZaznamFronty {
            udalost: UdalostFronty::Scrobble { ciel, akcia: p.akcia, postup: p.percenta },
            cas: p.cas,
        };
        if self.fronta().is_none() {
            return;
        }
        let poslat = self.smie(teraz) && self.klient().is_some();
        // klient a fronta sú dve polia – vezmú sa naraz
        let vysledok = match (poslat, self.klient.as_mut(), self.fronta.as_mut()) {
            (true, Some((k, _)), Some(f)) => Some(k.nahlas(f, z, teraz_s)),
            (_, _, Some(f)) => {
                if let Err(e) = f.pridaj(z) {
                    (self.hlas)(&format!("sledovanie pozretého: {e}"));
                }
                None
            }
            _ => None,
        };
        match vysledok {
            Some(Ok(Hlasenie::Odoslane)) => {
                self.odstup = PRVY_ODSTUP;
                self.stav_tokenu = "token platný";
            }
            Some(Ok(Hlasenie::Zaradene)) => {
                // čaká vo fronte – odstup podľa príčiny zistí najbližšie odoslanie fronty
                self.dalsi_pokus.get_or_insert(teraz + self.odstup);
            }
            Some(Ok(Hlasenie::Neiste)) => {}
            Some(Err(Chyba::Ulozenie(e))) => {
                (self.hlas)(&format!("sledovanie pozretého: fronta – {:?}", e.kind()))
            }
            Some(Err(e)) => {
                // služba hlásenie odmietla (4xx) – zahodené
                self.odmietnute += 1;
                if e.neprihlasene() {
                    self.odstup_po(&e, teraz);
                }
            }
            None => {}
        }
        self.suhrn(false);
    }

    /// Odošle čakajúcu frontu, keď smie (čas zo siete, odstup uplynul, služba nastavená).
    pub fn odosli_frontu(&mut self, teraz_s: u64) {
        let teraz = Instant::now();
        if !self.nastavene()
            || !self.smie(teraz)
            || self.fronta.as_ref().is_none_or(|f| f.fronta().je_prazdna())
        {
            return;
        }
        if self.klient().is_none() {
            return;
        }
        let (Some((k, _)), Some(f)) = (self.klient.as_mut(), self.fronta.as_mut()) else { return };
        match k.odosli_frontu(f, teraz_s) {
            Ok(v) => {
                self.odmietnute += u64::from(v.odmietnute);
                match v.prerusene {
                    Some(e) => self.odstup_po(&e, teraz),
                    None => {
                        self.dalsi_pokus = None;
                        self.odstup = PRVY_ODSTUP;
                        if v.odoslane > 0 {
                            self.stav_tokenu = "token platný";
                        }
                    }
                }
            }
            Err(e) => (self.hlas)(&format!("sledovanie pozretého: {e}")),
        }
        self.suhrn(false);
    }

    /// Kedy sa vlákno má zobudiť: najneskôr o minútu (súbor od procesu 1), skôr pri čakajúcej fronte po odstupe.
    pub fn dalsie_prebudenie(&self, teraz: Instant) -> Duration {
        let karta = self.neprecitane.map(|(t, _)| t.saturating_duration_since(teraz));
        let minuta = Duration::from_secs(60).min(karta.unwrap_or(Duration::MAX));
        match (self.fronta.as_ref().is_some_and(|f| !f.fronta().je_prazdna()), self.dalsi_pokus) {
            (true, Some(t)) => t.saturating_duration_since(teraz).max(Duration::from_secs(1)).min(minuta),
            _ => minuta,
        }
    }

    /// Súhrn číslami (nikdy tituly ani token).
    pub fn text_suhrnu(&self) -> String {
        let mut t = match &self.fronta {
            Some(f) => f.suhrn(),
            None => "sledovanie: odoslané 0, čaká 0, zahodené 0".into(),
        };
        for (n, slovo) in [
            (self.odmietnute, "odmietnuté"),
            (self.nerozpoznane, "nerozpoznané"),
            (self.bez_nastavenia, "bez nastavenia"),
        ] {
            if n > 0 {
                t += &format!(", {slovo} {n}");
            }
        }
        if !self.stav_tokenu.is_empty() {
            t += &format!(" · {}", self.stav_tokenu);
        }
        t
    }

    /// Súhrn do záznamu, keď sa zmenil – najviac raz za 10 min (`vynut` = hneď).
    pub fn suhrn(&mut self, vynut: bool) {
        let t = self.text_suhrnu();
        let zmena = self.posledny_suhrn.as_ref().is_none_or(|(s, _)| *s != t);
        let cas = self.posledny_suhrn.as_ref().is_none_or(|(_, kedy)| kedy.elapsed() >= SUHRN_KAZDYCH);
        if zmena && (vynut || cas) {
            (self.hlas)(&t);
            self.posledny_suhrn = Some((t, Instant::now()));
        }
    }

    /// Slučka vlákna: hlásenia z kanála (H68: aj zmeny zadané v krabičke), raz za minútu súbor od procesu 1, fronta
    /// po odstupe, súhrn.
    pub fn bez(mut self, rx: mpsc::Receiver<PrikazVlakna>) {
        self.start();
        loop {
            match rx.recv_timeout(self.dalsie_prebudenie(Instant::now())) {
                Ok(PrikazVlakna::Hlasenie(p)) => self.prikaz(p, teraz_s()),
                Ok(PrikazVlakna::Zmena(z, odpoved)) => {
                    let _ = odpoved.send(self.zmen(&z));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            self.docitaj_ak_je_cas();
            self.skontroluj_prijate();
            self.odosli_frontu(teraz_s());
            self.suhrn(false);
        }
    }
}

fn teraz_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Čas zo siete pre krabičku (R435): nie skorší než čas zostavenia KLÍČA, inak `None` – nič sa nepošle.
pub fn cas_siete() -> Option<u64> {
    crate::s3::cas_pre_overenie(teraz_s() as i64, crate::aktualizacia::cas() as i64).map(|t| t as u64)
}

/// Klient cez sieť KLÍČA: `https://` so zoznamom autorít Mozilla a časom zo siete, mená cez vlastné DNS
/// (`/etc/resolv.conf` z DHCP – ako doplnky); `http://` bez overenia (domáca sieť).
pub fn klient_siete(adresa: &str, token: &str) -> Result<Klient, Chyba> {
    let overenie: Option<Box<dyn orchidea_siet::tls::Overovac + Send + Sync>> =
        if adresa.starts_with("https://") {
            let cas = cas_siete().ok_or(Chyba::Vstup("čas zo siete ešte nie je"))?;
            Some(Box::new(orchidea_siet::x509::Overenie::mozilla(cas as i64).0))
        } else {
            None
        };
    let prenos = lyra_pozrete::PrenosSiete::novy(overenie).s_prekladom(crate::doplnky::prekladac_klica());
    // H60: jedno tempo služby pre celý proces (Moje zoznamy aj hlásenia pozretého) – najviac 2/s, odstup po 429/503
    Klient::novy(adresa, Some(token), Box::new(crate::tempo::PrenosSTempom(prenos)))
}

/// F (7. 12. – Moje zoznamy, vlastník: zoznamy sú zo služby sledovania): klient **len na čítanie** zoznamov
/// s nastavením z karty `SLEDOVANIE/` (to isté, čo prenesie zberač z PC – adresa a token nikde inde). Bez nastavenia
/// alebo karty `None`. Texty v češtine (`cs-CZ` – slovenčinu služba nemá).
pub fn klient_na_citanie() -> Option<Klient> {
    let disk = crate::s3::disk_karty()?;
    let o = OddielKarty::spustacieho_disku(&disk).ok()?;
    let n = nastavenie_na_karte(&KartaSledovania(o)).ok()??;
    let (adresa, token) = n.sluzba()?;
    let mut k = klient_siete(adresa, token).ok()?;
    k.jazyk = Some("cs-CZ".into());
    k.najviac_bajtov = NAJVIAC_BAJTOV_ZOZNAMOV;
    k.najviac_opakovani = OPAKOVANI_ZOZNAMOV;
    k.najdlhsie_cakanie = NAJDLHSIE_CAKANIE_ZOZNAMOV;
    Some(k)
}

/// Odpoveď služby pri zoznamoch najviac 4 MiB (A 7475778111).
const NAJVIAC_BAJTOV_ZOZNAMOV: usize = 4 << 20;
/// Opakovania po 429 (najviac 4) a 503 (5xx najviac 2) – klient ich počíta spolu, preto 2: spĺňa obe hranice.
/// Ostatné 5xx sa neopakujú; chyba siete raz (len čítanie).
const OPAKOVANI_ZOZNAMOV: u32 = 2;
/// Dlhší odstup (`Retry-After`) klient nečaká – vlákno servera médií by stálo; skúsi sa pri ďalšom otvorení.
const NAJDLHSIE_CAKANIE_ZOZNAMOV: Duration = Duration::from_secs(10);

/// H64/H68: nastavenie pre proces TV (kľúč TMDB, stav pre Nastavenia) – `None` = ešte nečítané; `Some(None)` = nie je.
static ZVEREJNENE: Mutex<Option<Option<Nastavenie>>> = Mutex::new(None);
/// H68: meno služby z karty (`SLEDOVANIE/APLIKACIA.TXT`) – `None` = ešte nečítané.
static MENO_SLUZBY: Mutex<Option<Option<String>>> = Mutex::new(None);

/// H64/H68: nastaví nastavenie procesu TV (vlákno sledovania po štarte a pri každej zmene).
fn nastav_zverejnene(n: Option<Nastavenie>) {
    *ZVEREJNENE.lock().unwrap_or_else(|e| e.into_inner()) = Some(n);
}

/// H489: kedy najskôr znova skúsiť kartu pre [`zverejnene`] a [`meno_sluzby`] po chybe čítania.
static ZVEREJNENE_ZNOVA: Mutex<Option<Instant>> = Mutex::new(None);

/// H489: číta z karty hodnotu, ktorú vlákno sledovania ešte nesprístupnilo (bez karty predvolená). Chyba = `None`
/// a ďalší pokus najskôr o pol minúty – „nie je“ sa z nej nestane.
fn z_karty_raz<T: Default>(citaj: impl FnOnce(&KartaSledovania) -> io::Result<T>) -> Option<T> {
    let znova = || ZVEREJNENE_ZNOVA.lock().unwrap_or_else(|e| e.into_inner());
    if znova().is_some_and(|t| Instant::now() < t) {
        return None;
    }
    let Some(o) = crate::s3::disk_karty().and_then(|d| OddielKarty::spustacieho_disku(&d).ok()) else {
        return Some(T::default());
    };
    let r = citaj(&KartaSledovania(o)).ok();
    *znova() = r.is_none().then(|| Instant::now() + Duration::from_secs(30));
    r
}

/// Nastavenie procesu TV; prvý raz (kým ho vlákno sledovania nesprístupnilo) z karty `SLEDOVANIE/` – jedno pripojenie.
fn zverejnene() -> Option<Nastavenie> {
    let k = || ZVEREJNENE.lock().unwrap_or_else(|e| e.into_inner());
    let mam = k().clone();
    if mam.is_some() {
        return mam.flatten();
    }
    let n = z_karty_raz(nastavenie_na_karte)?;
    k().get_or_insert(n).clone()
}

/// **H64:** kľúč TMDB vlastníka pre proces TV (služba plagátov – výber plagátu podľa jazyka); `None` = nie je
/// (plagáty ako pred H64). Nikdy do záznamu ([`ks::Tajne`] má `Debug` bez obsahu).
pub fn kluc_tmdb() -> Option<ks::Tajne> {
    zverejnene().and_then(|n| n.tmdb)
}

/// **H68:** stav na obrazovku Nastavení a stránku v sieti – len maska ([`ks::maska`]), nikdy celý kľúč či token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StavTokenov {
    /// kľúč TMDB: `Some(maska)` = zadaný
    pub tmdb: Option<String>,
    /// služba sledovania: `Some(maska tokenu)` = nastavená
    pub sluzba: Option<String>,
    /// meno služby z karty (`SLEDOVANIE/APLIKACIA.TXT`)
    pub meno_sluzby: Option<String>,
}

/// H68: maskovaný stav kľúča TMDB a služby sledovania v procese TV.
pub fn stav_tokenov() -> StavTokenov {
    let n = zverejnene();
    StavTokenov {
        tmdb: n.as_ref().and_then(|n| n.kluc_tmdb()).map(ks::maska),
        sluzba: n.as_ref().and_then(|n| n.sluzba()).map(|(_, t)| ks::maska(t)),
        meno_sluzby: meno_sluzby(),
    }
}

/// H68: uložená adresa a token služby (zmena len jedného z nich na stránke) – len v procese TV, nikdy von.
pub fn sluzba_v_krabicke() -> Option<(String, String)> {
    zverejnene().and_then(|n| n.sluzba().map(|(a, t)| (a.to_string(), t.to_string())))
}

/// H68: meno služby sledovania z karty (`SLEDOVANIE/APLIKACIA.TXT`); prvý raz pred štartom vlákna z karty.
pub fn meno_sluzby() -> Option<String> {
    let m = || MENO_SLUZBY.lock().unwrap_or_else(|e| e.into_inner());
    let mam = m().clone();
    if mam.is_some() {
        return mam.flatten();
    }
    let meno = z_karty_raz(meno_z_karty)?;
    m().get_or_insert(meno).clone()
}

/// Najdlhšie čakanie na vlákno sledovania pri zmene v krabičke (vlákno môže práve posielať hlásenie).
const CAKANIE_NA_VLAKNO: Duration = Duration::from_secs(30);

/// **H68:** zmena zadaná v krabičke → vlákno sledovania (uloží na kartu a sprístupní procesu TV); čaká na výsledok
/// najviac [`CAKANIE_NA_VLAKNO`]. Chyba je text bez obsahu zmeny.
pub fn zmen_v_krabicke(z: ks::Zmena) -> Result<(), String> {
    if !spusti_v_tv() {
        return Err("karta s nastavením nie je".into());
    }
    let h = HLASIC.get().ok_or("vlákno sledovania nebeží")?;
    let (tx, rx) = mpsc::channel();
    h.0.send(PrikazVlakna::Zmena(z, tx)).map_err(|_| "vlákno sledovania nebeží".to_string())?;
    rx.recv_timeout(CAKANIE_NA_VLAKNO).map_err(|_| "vlákno sledovania neodpovedá".to_string())?
}

/// Správa vláknu sledovania.
pub enum PrikazVlakna {
    /// hlásenie od hostiteľa prehrávača
    Hlasenie(Prikaz),
    /// H68: zmena zadaná v krabičke a kam poslať výsledok
    Zmena(ks::Zmena, mpsc::Sender<Result<(), String>>),
}

/// Hlásič – rozhranie pre hostiteľa prehrávača. Nikdy neblokuje (kanál do vlákna `sledovanie`).
#[derive(Debug, Clone)]
pub struct Hlasic(mpsc::Sender<PrikazVlakna>);

impl Hlasic {
    /// Spustí vlákno `sledovanie` s jadrom `s` a vráti hlásič.
    pub fn spusti<M: MiestoS3 + Clone + Send + 'static>(s: Sledovanie<M>) -> io::Result<Hlasic> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("sledovanie".into()).spawn(move || {
            let _ = crate::sys::nizka_priorita();
            s.bez(rx);
        })?;
        Ok(Hlasic(tx))
    }

    /// Start, pauza alebo stop (percentá 0–100) titulu – čas udalosti sa zapíše hneď.
    #[cfg_attr(not(test), allow(dead_code))] // zapojí hostiteľ prehrávača (F/D)
    pub fn nahlas(&self, titul: Titul, akcia: Akcia, percenta: f64) {
        let _ = self.0.send(PrikazVlakna::Hlasenie(Prikaz { titul, akcia, percenta, cas: teraz_s() }));
    }
}

/// Hlásič procesu TV (po [`spusti_v_tv`]).
static HLASIC: OnceLock<Hlasic> = OnceLock::new();

/// **Proces `klic --tv`:** spustí vlákno sledovania raz (karta s nastavením ORCHIDEA, `SLEDOVANIE/`, prijaté od
/// procesu 1, klient cez sieť KLÍČA); riadky súhrnu idú na štandardný výstup (záznam a zberač – len čísla).
/// Vráti `false`, keď karta nie je.
pub fn spusti_v_tv() -> bool {
    if HLASIC.get().is_some() {
        return true;
    }
    // H372: bez karty sa súbor API-TOKENY.TXT nečíta – riadok o adrese S3 do denníka (bez adresy)
    let Some(disk) = crate::s3::disk_karty() else {
        println!("S3_ADRESA zdroj=ziadna dovod=karta_nenajdena");
        return false;
    };
    let Ok(oddiel) = OddielKarty::spustacieho_disku(&disk) else {
        println!("S3_ADRESA zdroj=ziadna dovod=oddiely_karty_nenajdene");
        return false;
    };
    // H68: 1. oddiel karty (posledný v zozname R420) – súbor API-TOKENY.TXT vedľa SKLENIK.TXT
    let prvy = oddiel
        .oddiely
        .last()
        .cloned()
        .map(|o| crate::api_tokeny::KorenOddielu(OddielKarty { oddiely: vec![o] }));
    let mut s = Sledovanie::nove(
        KartaSledovania(oddiel),
        PathBuf::from(PRIJATE),
        Box::new(klient_siete),
        Box::new(cas_siete),
        Box::new(|t: &str| println!("{t}")),
    )
    .so_zverejnenim_tmdb();
    match prvy {
        Some(m) => s = s.so_suborom_tokenov(Box::new(m)),
        None => println!("S3_ADRESA zdroj=ziadna dovod=prvy_oddiel_nenajdeny"),
    }
    match Hlasic::spusti(s) {
        Ok(h) => HLASIC.set(h).is_ok() || HLASIC.get().is_some(),
        Err(_) => false,
    }
}

/// **Rozhranie pre hostiteľa prehrávača (F/D) v procese TV:** start, pauza alebo stop titulu s percentami (0–100).
/// Nikdy neblokuje; bez spusteného vlákna ([`spusti_v_tv`]) alebo bez nastavenia služby sa nič nestane. Obsah zo
/// servera S3 sa nehlási (sleduje ho server S3).
#[cfg_attr(not(test), allow(dead_code))] // zapojí hostiteľ prehrávača (F/D)
pub fn nahlas(titul: Titul, akcia: Akcia, percenta: f64) {
    if let Some(h) = HLASIC.get() {
        h.nahlas(titul, akcia, percenta);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use lyra_pozrete::{Odpoved, Prenos};
    use orchidea_siet::http::{Hlavicka, Metoda, Url};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    const TOKEN: &str = "tajny-token-123";
    const ADRESA: &str = "https://sluzba.example";

    fn docasny(meno: &str) -> PathBuf {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = std::env::temp_dir().join(format!("klic-h17-{meno}-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// Všetky súbory priečinka (obsah ako text) – kontrola, kde je token.
    fn subory(d: &Path) -> Vec<(String, String)> {
        let mut v = Vec::new();
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                v.extend(subory(&e.path()));
            } else {
                let b = std::fs::read(e.path()).unwrap_or_default();
                v.push((e.path().display().to_string(), String::from_utf8_lossy(&b).to_string()));
            }
        }
        v
    }

    /// Skúšobná služba v pamäti (nikdy skutočná služba): scrobble (201 pre známy token, inak 401), hľadanie filmov
    /// a seriálov; `vypadok` = chyba siete pred odoslaním.
    #[derive(Clone, Default)]
    struct Sluzba {
        vypadok: Arc<AtomicBool>,
        prijate: Arc<Mutex<Vec<String>>>,
    }

    impl Prenos for Sluzba {
        fn posli(
            &mut self,
            metoda: Metoda,
            url: &Url,
            polia: &[(&str, &str)],
            telo: Option<&[u8]>,
        ) -> Result<Odpoved, Chyba> {
            if self.vypadok.load(Ordering::SeqCst) {
                return Err(Chyba::Siet {
                    chyba: orchidea_siet::http::Chyba::Spojenie(io::ErrorKind::ConnectionRefused.into()),
                    odoslane: false,
                });
            }
            let token_ok =
                polia.iter().any(|(k, v)| *k == "Authorization" && *v == format!("Bearer {TOKEN}"));
            let telo = String::from_utf8_lossy(telo.unwrap_or_default()).to_string();
            self.prijate.lock().unwrap().push(format!("{metoda:?} {} {telo}", url.cesta));
            let (stav, odpoved) = if !token_ok {
                (401, r#"{"error":"unauthorized"}"#.to_string())
            } else if url.cesta.starts_with("/api/v1/scrobble") {
                (201, r#"{"action":"start","progress":1.0}"#.to_string())
            } else if url.cesta.starts_with("/api/v1/catalog/movies/search") {
                (
                    200,
                    r#"[{"title":"Matrix","year":1999,"ids":{"tmdb":603}},
                        {"title":"Matrix","year":2021,"ids":{"tmdb":624860}},
                        {"title":"Iný film","year":1999,"ids":{"tmdb":1}}]"#
                        .to_string(),
                )
            } else if url.cesta.starts_with("/api/v1/catalog/shows/search") {
                (200, r#"{"results":[{"title":"Seriál","year":2019,"ids":{"tmdb":77}}]}"#.to_string())
            } else {
                (404, "{}".to_string())
            };
            Ok(Odpoved {
                hlavicka: Hlavicka { stav, dovod: String::new(), polia: Vec::new() },
                telo: Box::new(io::Cursor::new(odpoved.into_bytes())),
            })
        }
    }

    struct Skuska {
        karta: PathBuf,
        prijate: PathBuf,
        sluzba: Sluzba,
        riadky: Arc<Mutex<Vec<String>>>,
        s: Sledovanie<crate::s3::Priecinok>,
    }

    fn skuska(meno: &str, cas: Option<u64>) -> Skuska {
        let d = docasny(meno);
        let (karta, prijate) = (d.join("karta").join(PRIECINOK), d.join("run").join("nastavenie.txt"));
        let sluzba = Sluzba::default();
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let (sl, r) = (sluzba.clone(), riadky.clone());
        let s = Sledovanie::nove(
            crate::s3::Priecinok(karta.clone()),
            prijate.clone(),
            Box::new(move |a: &str, t: &str| {
                let mut k = Klient::novy(a, Some(t), Box::new(sl.clone()))?.s_cakanim(Box::new(|_| {}));
                k.najviac_opakovani = 0;
                Ok(k)
            }),
            Box::new(move || cas),
            Box::new(move |t: &str| r.lock().unwrap().push(t.to_string())),
        );
        Skuska { karta, prijate, sluzba, riadky, s }
    }

    fn film(n: u64) -> Titul {
        Titul::Ciel(Ciel::Film(Identifikatory::tmdb(n)))
    }

    fn hlas(s: &mut Skuska, titul: Titul, akcia: Akcia, percenta: f64, cas: u64) {
        s.s.prikaz(Prikaz { titul, akcia, percenta, cas }, cas);
    }

    #[test]
    fn nastavenie_na_karte_ulozenie_nacitanie_odobratie() {
        let d = docasny("karta");
        let m = crate::s3::Priecinok(d.clone());
        assert_eq!(nastavenie_na_karte(&m).unwrap(), None);
        let n = Nastavenie::platne(10, ADRESA, TOKEN).unwrap();
        uloz_na_kartu(&m, &n, None).unwrap();
        assert_eq!(nastavenie_na_karte(&m).unwrap(), Some(n.clone()));
        {
            use std::os::unix::fs::PermissionsExt;
            let p = d.join(format!("{SLOT_NASTAVENIA}-1"));
            assert_eq!(std::fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let o = Nastavenie::odobrate(11);
        uloz_na_kartu(&m, &o, Some(&n)).unwrap();
        assert_eq!(nastavenie_na_karte(&m).unwrap(), Some(o.clone()), "verzia odobratia ostáva");
        for (c, t) in subory(&d) {
            assert!(!t.contains(TOKEN), "token ostal v {c}");
        }
        // poškodený novší slot → platí starší (CRC-32)
        let n12 = Nastavenie::platne(12, ADRESA, TOKEN).unwrap();
        uloz_na_kartu(&m, &n12, Some(&o)).unwrap();
        let najnovsi = (1..=2)
            .map(|i| d.join(format!("{SLOT_NASTAVENIA}-{i}")))
            .max_by_key(|p| std::fs::read(p).unwrap()[4]);
        let mut b = std::fs::read(najnovsi.as_ref().unwrap()).unwrap();
        let i = b.len() / 2;
        b[i] ^= 0x55;
        std::fs::write(najnovsi.unwrap(), b).unwrap();
        assert_eq!(nastavenie_na_karte(&m).unwrap().map(|n| n.verzia), Some(11));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Žiadosť a odpoveď cez skúšobný zberač (bez siete – odpovedá kódom KORENÍ, ktorý používa aj zberač): prvá
    /// otázka s verziou 0 dostane celé nastavenie, ďalšia len verziu; odobratie príde ako vyššia verzia; starší
    /// zberač a chyba siete nič nezmenia.
    #[test]
    fn ziadost_a_odpoved_cez_skusobny_zberac() {
        let d = docasny("zberac");
        let prijate = d.join("run").join("sledovanie").join("nastavenie.txt");
        let na_zberaci = Arc::new(Mutex::new(Some(Nastavenie::platne(20, ADRESA, TOKEN).unwrap())));
        let ziadosti = Arc::new(Mutex::new(Vec::<Sprava>::new()));
        let (z, ziad) = (na_zberaci.clone(), ziadosti.clone());
        let mut zberac = move |s: Sprava| -> Result<Vec<u8>, String> {
            assert_eq!(s.pole("ziadost"), Some(ks::ZIADOST));
            let mam = s.pole(POLE_VERZIE).and_then(|v| v.parse().ok()).unwrap_or(0);
            ziad.lock().unwrap().push(s);
            Ok(ks::odpoved_krabicke(z.lock().unwrap().as_ref(), mam))
        };
        let identita = Sprava::nova().s("zariadenie", "Raspberry Pi 5").s("verzia", "h17h17a");
        let (dalej, riadok) = opytaj_sa_zberaca(&mut zberac, identita.clone(), &prijate);
        assert_eq!(dalej, OTAZKA_KAZDYCH);
        assert_eq!(
            riadok.as_deref(),
            Some("sledovanie pozretého: zberač poslal nastavenie (verzia 20, platné)")
        );
        assert_eq!(citaj_prijate(&prijate).unwrap().sluzba(), Some((ADRESA, TOKEN)));
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&prijate).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(
                std::fs::metadata(prijate.parent().unwrap()).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        assert_eq!(opytaj_sa_zberaca(&mut zberac, identita.clone(), &prijate), (OTAZKA_KAZDYCH, None));
        let v: Vec<Option<String>> =
            ziadosti.lock().unwrap().iter().map(|s| s.pole(POLE_VERZIE).map(str::to_string)).collect();
        assert_eq!(v, [Some("0".to_string()), Some("20".to_string())]);
        assert_eq!(ziadosti.lock().unwrap()[1].pole("verzia"), Some("h17h17a"), "verzia KLÍČA ostáva");
        // odobratie
        *na_zberaci.lock().unwrap() = Some(Nastavenie::odobrate(21));
        let (_, riadok) = opytaj_sa_zberaca(&mut zberac, identita.clone(), &prijate);
        assert_eq!(
            riadok.as_deref(),
            Some("sledovanie pozretého: zberač poslal nastavenie (verzia 21, odobraté)")
        );
        assert!(!std::fs::read_to_string(&prijate).unwrap().contains(TOKEN));
        // server po reštarte nič nemá – krabička si nechá svoje
        *na_zberaci.lock().unwrap() = None;
        assert_eq!(opytaj_sa_zberaca(&mut zberac, identita.clone(), &prijate), (OTAZKA_KAZDYCH, None));
        assert_eq!(citaj_prijate(&prijate).map(|n| n.verzia), Some(21));
        // starší zberač a sieť
        let mut stary = |_: Sprava| Err(format!("zberač: {}", sklenik_korene::zber::BEZ_ZNACKY));
        assert_eq!(opytaj_sa_zberaca(&mut stary, identita.clone(), &prijate), (OTAZKA_STARY_ZBERAC, None));
        let mut siet = |_: Sprava| Err("spojenie: odmietnuté".to_string());
        assert_eq!(opytaj_sa_zberaca(&mut siet, identita, &prijate), (OTAZKA_PO_CHYBE, None));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Bez nastavenia sa hlásenie neuloží ani nepošle; po prijatí nastavenia (súbor od procesu 1) ide na kartu
    /// a hlásenie hneď službe.
    #[test]
    fn bez_nastavenia_nic_potom_hned_sluzbe() {
        let mut s = skuska("start", Some(1_796_472_000));
        s.s.start();
        hlas(&mut s, film(603), Akcia::Start, 0.0, 1_796_472_000);
        assert!(s.sluzba.prijate.lock().unwrap().is_empty());
        assert!(!s.karta.join(format!("{SLOT_FRONTY}-1")).exists(), "bez nastavenia nič na karte");
        zapis_prijate(&s.prijate, &Nastavenie::platne(30, ADRESA, TOKEN).unwrap()).unwrap();
        s.s.skontroluj_prijate();
        assert!(s.s.nastavene() && s.s.verzia() == 30);
        assert_eq!(
            nastavenie_na_karte(&crate::s3::Priecinok(s.karta.clone())).unwrap().map(|n| n.verzia),
            Some(30)
        );
        hlas(&mut s, film(603), Akcia::Start, 12.34, 1_796_472_010);
        let prijate = s.sluzba.prijate.lock().unwrap().clone();
        assert_eq!(prijate.len(), 1, "{prijate:?}");
        assert!(
            prijate[0].starts_with("Post /api/v1/scrobble") && prijate[0].contains(r#""action":"start""#)
        );
        assert!(prijate[0].contains(r#""progress":12.3"#) && prijate[0].contains(r#""tmdb":603"#));
        assert!(s.s.text_suhrnu().starts_with("sledovanie: odoslané 1, čaká 0"), "{}", s.s.text_suhrnu());
        // nižšia verzia od procesu 1 sa nepoužije
        zapis_prijate(&s.prijate, &Nastavenie::odobrate(29)).unwrap();
        s.s.skontroluj_prijate();
        assert!(s.s.nastavene());
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
    }

    /// Výpadok siete: hlásenia čakajú vo fronte na karte (start nahradí pause, stop ostane), po návrate siete sa
    /// odošlú v poradí; bez času zo siete sa nič neposiela.
    #[test]
    fn fronta_pri_vypadku_siete() {
        let mut s = skuska("fronta", Some(1_796_472_000));
        s.s.pouzi(Nastavenie::platne(40, ADRESA, TOKEN).unwrap());
        s.sluzba.vypadok.store(true, Ordering::SeqCst);
        hlas(&mut s, film(1), Akcia::Start, 0.0, 1_796_472_000);
        hlas(&mut s, film(1), Akcia::Pauza, 40.0, 1_796_472_100);
        hlas(&mut s, film(2), Akcia::Stop, 95.0, 1_796_472_200);
        // fronta prežije reštart vlákna (karta)
        let mut f = FrontaNaKarte(crate::s3::Priecinok(s.karta.clone()));
        let na_karte = f.nacitaj().unwrap();
        assert_eq!(na_karte.len(), 2, "pause nahradil start: {na_karte:?}");
        assert!(s.s.text_suhrnu().contains("čaká 2"), "{}", s.s.text_suhrnu());
        assert!(s.s.dalsie_prebudenie(Instant::now()) <= Duration::from_secs(60));
        // sieť späť, odstup uplynul
        s.sluzba.vypadok.store(false, Ordering::SeqCst);
        s.s.dalsi_pokus = None;
        s.s.odosli_frontu(1_796_472_300);
        let prijate = s.sluzba.prijate.lock().unwrap().clone();
        assert_eq!(prijate.len(), 2, "{prijate:?}");
        assert!(prijate[0].contains(r#""tmdb":1"#) && prijate[0].contains(r#""action":"pause""#));
        assert!(prijate[1].contains(r#""tmdb":2"#) && prijate[1].contains(r#""action":"stop""#));
        assert!(f.nacitaj().unwrap().is_empty(), "fronta na karte prázdna");
        assert!(s.s.text_suhrnu().starts_with("sledovanie: odoslané 2, čaká 0"), "{}", s.s.text_suhrnu());
        // bez času zo siete: do fronty, nič von
        let mut bez_casu = skuska("bez-casu", None);
        bez_casu.s.pouzi(Nastavenie::platne(41, ADRESA, TOKEN).unwrap());
        hlas(&mut bez_casu, film(3), Akcia::Stop, 90.0, 5);
        bez_casu.s.odosli_frontu(6);
        assert!(bez_casu.sluzba.prijate.lock().unwrap().is_empty());
        assert!(bez_casu.s.text_suhrnu().contains("čaká 1"));
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
        let _ = std::fs::remove_dir_all(bez_casu.karta.parent().unwrap().parent().unwrap());
    }

    /// Token `tajny-token-123` ani adresa služby sa neobjavia v riadkoch záznamu, súhrne, `Debug`, chybách ani
    /// vo fronte na karte; neplatný token = stav „token neplatný“; po odobratí nie je token v žiadnom súbore karty.
    #[test]
    fn token_sa_nikde_neobjavi() {
        let mut s = skuska("tajomstvo", Some(1_796_472_000));
        zapis_prijate(&s.prijate, &Nastavenie::platne(50, ADRESA, TOKEN).unwrap()).unwrap();
        s.s.start();
        hlas(&mut s, film(7), Akcia::Start, 1.0, 1_796_472_000);
        s.sluzba.vypadok.store(true, Ordering::SeqCst);
        hlas(&mut s, film(7), Akcia::Stop, 99.0, 1_796_472_500);
        // neplatný token z PC (vyššia verzia) – služba odpovie 401
        s.sluzba.vypadok.store(false, Ordering::SeqCst);
        s.s.pouzi(Nastavenie::platne(51, ADRESA, "iny-token").unwrap());
        s.s.odosli_frontu(1_796_472_600);
        assert!(s.s.text_suhrnu().contains("token neplatný"), "{}", s.s.text_suhrnu());
        let chyba = Klient::novy(ADRESA, Some(TOKEN), Box::new(s.sluzba.clone())).unwrap().ja().unwrap_err();
        let mut vypisy = s.riadky.lock().unwrap().clone();
        vypisy.extend([
            format!("{:?}", s.s),
            s.s.text_suhrnu(),
            format!("{:?}", Titul::film_tmdb("603")),
            format!("{:?}", citaj_prijate(&s.prijate)),
            format!("{chyba} {chyba:?}"),
            format!("{:?}", Prikaz { titul: film(7), akcia: Akcia::Stop, percenta: 1.0, cas: 1 }),
        ]);
        for v in &vypisy {
            assert!(!v.contains(TOKEN) && !v.contains("iny-token") && !v.contains("sluzba.example"), "{v}");
            assert!(!v.contains("603") && !v.contains("tmdb"), "titul v zázname: {v}");
        }
        assert!(vypisy.iter().any(|v| v.contains("verzia 51, platné")), "{vypisy:?}");
        for (c, t) in subory(&s.karta).into_iter().filter(|(c, _)| c.contains(SLOT_FRONTY)) {
            assert!(!t.contains(TOKEN), "{c}");
        }
        // odobratie: token ani čakajúce hlásenia nikde na karte
        s.s.pouzi(Nastavenie::odobrate(52));
        assert!(!s.s.nastavene());
        for (c, t) in subory(&s.karta) {
            assert!(
                !t.contains(TOKEN) && !t.contains("iny-token") && !t.contains(r#""tmdb""#),
                "{c}: zvyšok"
            );
        }
        let riadky = s.riadky.lock().unwrap().clone();
        assert!(riadky.iter().any(|r| r.contains("odobraté – token zmazaný z karty")), "{riadky:?}");
        hlas(&mut s, film(8), Akcia::Start, 0.0, 1_796_472_700);
        assert!(s.s.text_suhrnu().contains("bez nastavenia 1"));
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
    }

    /// **H64:** kľúč TMDB zberač → krabička: odpoveď zberača (kód KORENÍ) → súbor od procesu 1 → vlákno sledovania →
    /// karta (sloty nastavenia) a pamäť procesu TV ([`kluc_tmdb`]); v riadkoch záznamu, súhrne ani `Debug` nie je;
    /// odobratie ho zmaže z karty aj z pamäte procesu TV. (Jediná skúška, ktorá mení spoločný kľúč procesu.)
    #[test]
    fn kluc_tmdb_zo_zberaca_na_krabicku_bez_uniku() {
        const KLUC: &str = "fedcba9876543210fedcba9876543210";
        let mut s = skuska("tmdb", Some(1_796_472_000));
        s.s = s.s.so_zverejnenim_tmdb();
        let n = Nastavenie::platne(60, ADRESA, TOKEN).unwrap().s_tmdb(ks::over_kluc_tmdb(KLUC).ok());
        let mut zberac = |z: Sprava| -> Result<Vec<u8>, String> {
            let mam = z.pole(POLE_VERZIE).and_then(|v| v.parse().ok()).unwrap_or(0);
            Ok(ks::odpoved_krabicke(Some(&n), mam))
        };
        let (_, riadok) = opytaj_sa_zberaca(&mut zberac, Sprava::nova(), &s.prijate);
        assert_eq!(
            riadok.as_deref(),
            Some("sledovanie pozretého: zberač poslal nastavenie (verzia 60, platné, kľúč TMDB)")
        );
        s.s.start();
        assert_eq!(kluc_tmdb().as_ref().map(ks::Tajne::odhal), Some(KLUC), "procesu TV v pamäti");
        let na_karte = nastavenie_na_karte(&crate::s3::Priecinok(s.karta.clone())).unwrap().unwrap();
        assert_eq!(na_karte.kluc_tmdb(), Some(KLUC));
        let mut vypisy = s.riadky.lock().unwrap().clone();
        vypisy.extend([
            format!("{:?}", s.s),
            s.s.text_suhrnu(),
            format!("{:?}", kluc_tmdb()),
            format!("{na_karte:?}"),
            riadok.unwrap_or_default(),
        ]);
        for v in &vypisy {
            assert!(!v.contains(KLUC) && !v.contains(TOKEN), "{v}");
        }
        assert!(
            vypisy.iter().any(|v| v.contains("verzia 60, platné, kľúč TMDB – uložené na kartu")),
            "{vypisy:?}"
        );
        // odobratie: kľúč preč z karty aj z pamäte procesu TV
        s.s.pouzi(Nastavenie::odobrate(61));
        assert!(kluc_tmdb().is_none());
        for (c, t) in subory(&s.karta) {
            assert!(!t.contains(KLUC), "{c}: kľúč TMDB ostal");
        }
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
    }

    /// **H68:** zmena v krabičke (ovládač, stránka, súbor na karte) a spojenie so zberačom po častiach: kľúč TMDB
    /// zadaný v krabičke prežije novší token zo zberača; služba zo zberača, ktorú krabička ešte nemala, sa prevezme;
    /// odobratie v krabičke zmaže kľúč z oboch slotov; v zázname len „kľúč TMDB zadaný v krabičke“; súbor
    /// `API-TOKENY.TXT` sa pri štarte prenesie a prepíše; zmena cez kanál vlákna dostane odpoveď.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h68_zmena_v_krabicke_a_zlucenie_so_zberacom() {
        const KLUC: &str = "fedcba9876543210fedcba9876543210";
        let mut s = skuska("h68", Some(1_796_472_000));
        let m = crate::s3::Priecinok(s.karta.clone());
        // zberač: služba vo verzii 100 (kľúč TMDB nikdy)
        let pc = Nastavenie::platne(100, ADRESA, TOKEN).unwrap().s_verziami_casti(None);
        zapis_prijate(&s.prijate, &pc).unwrap();
        s.s.start();
        assert!(s.s.nastavene() && s.s.verzia() == 100);
        // kľúč TMDB zadaný v krabičke (verzia = čas zo siete)
        s.s.zmen(&ks::Zmena::Tmdb(ks::over_kluc_tmdb(KLUC).ok())).unwrap();
        let k = nastavenie_na_karte(&m).unwrap().unwrap();
        assert_eq!(
            (k.kluc_tmdb(), k.verzia, k.zmena_tmdb, k.zmena_sluzby),
            (Some(KLUC), 1_796_472_000, Some(1_796_472_000), Some(100))
        );
        // zberač neskôr zmení len token – kľúč z krabičky ostane
        let pc2 =
            Nastavenie { verzia: 1_796_473_000, ..Nastavenie::platne(1, ADRESA, "novy-token").unwrap() }
                .s_verziami_casti(Some(&pc));
        zapis_prijate(&s.prijate, &pc2).unwrap();
        s.s.pouzi(citaj_prijate(&s.prijate).unwrap());
        let k = nastavenie_na_karte(&m).unwrap().unwrap();
        assert_eq!((k.sluzba().unwrap().1, k.kluc_tmdb()), ("novy-token", Some(KLUC)));
        // to isté znova (proces 1 po reštarte) – nič sa nemení ani nezapisuje
        let riadkov = s.riadky.lock().unwrap().len();
        s.s.pouzi(pc2.clone());
        assert_eq!(s.riadky.lock().unwrap().len(), riadkov);
        // odobratie kľúča v krabičke – z oboch slotov preč, služba ostane
        s.s.zmen(&ks::Zmena::Tmdb(None)).unwrap();
        for (c, t) in subory(&s.karta) {
            assert!(!t.contains(KLUC), "{c}: kľúč ostal");
        }
        assert!(s.s.nastavene());
        // odobratie služby v krabičke – token preč
        s.s.zmen(&ks::Zmena::Sluzba(None)).unwrap();
        assert!(!s.s.nastavene());
        for (c, t) in subory(&s.karta) {
            assert!(!t.contains("novy-token") && !t.contains(TOKEN), "{c}: token ostal");
        }
        let riadky = s.riadky.lock().unwrap().clone();
        assert!(riadky.iter().any(|r| r.contains("kľúč TMDB zadaný v krabičke")), "{riadky:?}");
        assert!(riadky.iter().any(|r| r.contains("služba sledovania odobratá v krabičke")), "{riadky:?}");
        for r in &riadky {
            assert!(
                !r.contains(KLUC)
                    && !r.contains(TOKEN)
                    && !r.contains("novy-token")
                    && !r.contains("sluzba.example"),
                "{r}"
            );
        }
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
        // súbor API-TOKENY.TXT pri štarte vlákna; zmena cez kanál vlákna
        let Skuska { karta, prijate, s: jadro, riadky, .. } = skuska("h68-subor", Some(1_796_472_000));
        let prvy = karta.parent().unwrap().join("prvy-oddiel");
        std::fs::create_dir_all(&prvy).unwrap();
        std::fs::write(prvy.join(crate::api_tokeny::SUBOR_TOKENOV), format!("tmdb={KLUC}\r\n")).unwrap();
        let _ = prijate;
        let jadro = jadro.so_suborom_tokenov(Box::new(crate::s3::Priecinok(prvy.clone())));
        let h = Hlasic::spusti(jadro).unwrap();
        let (tx, rx) = mpsc::channel();
        let adresa = ks::over_adresu(ADRESA).unwrap();
        h.0.send(PrikazVlakna::Zmena(ks::Zmena::Sluzba(Some((adresa, ks::over_token(TOKEN).unwrap()))), tx))
            .unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), Ok(()));
        let k = nastavenie_na_karte(&crate::s3::Priecinok(karta.clone())).unwrap().unwrap();
        assert_eq!((k.kluc_tmdb(), k.sluzba().map(|x| x.1)), (Some(KLUC), Some(TOKEN)));
        let subor = std::fs::read_to_string(prvy.join(crate::api_tokeny::SUBOR_TOKENOV)).unwrap();
        assert!(!subor.contains(KLUC) && subor.contains("prenesené"), "{subor}");
        assert!(
            riadky
                .lock()
                .unwrap()
                .iter()
                .any(|r| r.contains("API tokeny: zo súboru na karte – kľúč TMDB zadaný v krabičke"))
        );
        let _ = std::fs::remove_dir_all(karta.parent().unwrap().parent().unwrap());
    }

    /// **H372 – 1. oddiel práve zaneprázdnený** (iný proces KLÍČA ho má pripojený len na čítanie → `EBUSY`): prenos
    /// `API-TOKENY.TXT` sa neskončí prvým neúspechom – skúša sa znova (odstup bez spánku v skúške), kým sa oddiel
    /// nepripojí; denník: prvý pokus s dôvodom, potom výsledok s číslom pokusu, bez hodnôt.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h372_prenos_tokenov_po_zaneprazdnenom_oddiele() {
        const KLUC: &str = "fedcba9876543210fedcba9876543210";
        #[derive(Clone)]
        struct Zaneprazdneny(crate::s3::Priecinok, std::sync::Arc<Mutex<u32>>);
        impl MiestoS3 for Zaneprazdneny {
            fn otvor(&self) -> io::Result<crate::s3::Otvorene> {
                let mut n = self.1.lock().unwrap();
                *n += 1;
                if *n <= 2 {
                    return Err(io::Error::new(io::ErrorKind::ResourceBusy, "EBUSY"));
                }
                self.0.otvor()
            }
        }
        let Skuska { karta, s: jadro, riadky, .. } = skuska("h372-zaneprazdneny", Some(1_796_472_000));
        let prvy = karta.parent().unwrap().join("prvy-oddiel");
        std::fs::create_dir_all(&prvy).unwrap();
        std::fs::write(prvy.join(crate::api_tokeny::SUBOR_TOKENOV), format!("tmdb={KLUC}\r\n")).unwrap();
        let pokusy = std::sync::Arc::new(Mutex::new(0));
        let cakania = std::sync::Arc::new(Mutex::new(Vec::new()));
        let c = cakania.clone();
        let mut jadro = jadro
            .so_suborom_tokenov(Box::new(Zaneprazdneny(crate::s3::Priecinok(prvy.clone()), pokusy.clone())))
            .s_cakanim(Box::new(move |d| c.lock().unwrap().push(d)));
        jadro.start();
        // 2 × zaneprázdnený, potom čítanie a (H372 O1) zvlášť prepis
        assert_eq!(*pokusy.lock().unwrap(), 4);
        assert_eq!(*cakania.lock().unwrap(), [ODSTUP_TOKENOV; 2]);
        let subor = std::fs::read_to_string(prvy.join(crate::api_tokeny::SUBOR_TOKENOV)).unwrap();
        assert!(!subor.contains(KLUC) && subor.contains("prenesené"), "{subor}");
        let r = riadky.lock().unwrap().clone();
        assert!(
            r.iter().any(|x| x == "API_TOKENY prenos=chyba dovod=pripojenie_resource_busy polia=? pokus=1"),
            "{r:?}"
        );
        assert!(r.iter().any(|x| x == "API_TOKENY prenos=ok dovod=ok polia=tmdb prepis=ok pokus=3"), "{r:?}");
        assert!(r.iter().any(|x| x == "S3_ADRESA zdroj=ziadna dovod=v_subore_nie_je pokus=3"), "{r:?}");
        assert!(r.iter().all(|x| !x.contains(KLUC)), "{r:?}");
        let _ = std::fs::remove_dir_all(karta.parent().unwrap().parent().unwrap());
    }

    /// **H489 – karta zaneprázdnená pri štarte vlákna** (05, 30. 12. 2026): kľúč TMDB zadaný v krabičke a novší ako
    /// nastavenie zberača nesmie z karty zmiznúť len preto, že sa pri štarte nedal prečítať a o chvíľu sa už dal
    /// prepísať. Kým sa karta neprečíta, nič sa do nej nezapíše; po uvoľnení platí to, čo si človek nastavil.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore)]
    fn h489_nastavenie_cloveka_prezije_zaneprazdnenu_kartu() {
        const KLUC: &str = "fedcba9876543210fedcba9876543210";
        #[derive(Clone)]
        struct Zaneprazdnena(crate::s3::Priecinok, Arc<Mutex<u32>>);
        impl MiestoS3 for Zaneprazdnena {
            fn otvor(&self) -> io::Result<Otvorene> {
                let mut n = self.1.lock().unwrap();
                if *n > 0 {
                    *n -= 1;
                    return Err(io::Error::from_raw_os_error(16));
                }
                self.0.otvor()
            }
        }
        let d = docasny("h489");
        let (karta, prijate) = (d.join("karta").join(PRIECINOK), d.join("run").join("nastavenie.txt"));
        let miesto = crate::s3::Priecinok(karta.clone());
        // človek: kľúč TMDB aj služba zadané v krabičke (novšie ako zberač)
        let moje = Nastavenie::platne(1_796_472_000, ADRESA, TOKEN)
            .unwrap()
            .s_tmdb(ks::over_kluc_tmdb(KLUC).ok())
            .s_verziami_casti(None);
        uloz_na_kartu(&miesto, &moje, None).unwrap();
        zapis_prijate(&prijate, &Nastavenie::odobrate(100)).unwrap();
        let zaneprazdnena = Arc::new(Mutex::new(1));
        let riadky = Arc::new(Mutex::new(Vec::new()));
        let r = riadky.clone();
        let mut s = Sledovanie::nove(
            Zaneprazdnena(miesto.clone(), zaneprazdnena.clone()),
            prijate,
            Box::new(|_: &str, _: &str| Err(Chyba::Vstup("skúška bez siete"))),
            Box::new(|| Some(1_796_473_000)),
            Box::new(move |t: &str| r.lock().unwrap().push(t.to_string())),
        );
        s.start();
        s.skontroluj_prijate();
        let na_karte = nastavenie_na_karte(&miesto).unwrap().unwrap();
        assert_eq!(
            (na_karte.kluc_tmdb(), na_karte.sluzba().map(|x| x.1)),
            (Some(KLUC), Some(TOKEN)),
            "karta: {:?}",
            riadky.lock().unwrap()
        );
        std::thread::sleep(dalsi_pokus(0));
        s.docitaj_ak_je_cas();
        assert!(s.nastavene(), "nastavenie sa po uvoľnení karty načíta");
        assert_eq!(nastavenie_na_karte(&miesto).unwrap().unwrap(), na_karte, "karta bez zmeny");
        assert!(riadky.lock().unwrap().iter().all(|r| !r.contains("token zmazaný")), "{riadky:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Vlákno a hlásič: hostiteľ len pošle hlásenie do kanála (nečaká), vlákno ho odošle službe; bez spusteného
    /// vlákna procesu TV je `nahlas` bez účinku.
    #[test]
    fn vlakno_a_hlasic() {
        let Skuska { karta, prijate, sluzba, s: jadro, .. } = skuska("vlakno", Some(1_796_472_000));
        zapis_prijate(&prijate, &Nastavenie::platne(70, ADRESA, TOKEN).unwrap()).unwrap();
        nahlas(film(4), Akcia::Start, 0.0);
        let h = Hlasic::spusti(jadro).unwrap();
        h.nahlas(film(5), Akcia::Start, 3.0);
        let od = Instant::now();
        while sluzba.prijate.lock().unwrap().is_empty() {
            assert!(od.elapsed() < Duration::from_secs(10), "vlákno hlásenie neodoslalo");
            std::thread::sleep(Duration::from_millis(20));
        }
        let prijate_sluzbou = sluzba.prijate.lock().unwrap().clone();
        assert_eq!(prijate_sluzbou.len(), 1, "{prijate_sluzbou:?}");
        assert!(prijate_sluzbou[0].contains(r#""tmdb":5"#));
        assert!(!format!("{h:?}").contains(TOKEN));
        let _ = std::fs::remove_dir_all(karta.parent().unwrap().parent().unwrap());
    }

    /// Rozpoznanie titulu: tmdb_id, značka v mene, katalóg len pri jednoznačnej zhode (názov a rok), domáce video nie.
    #[test]
    fn rozpoznanie_titulu() {
        assert_eq!(Titul::film_tmdb("603"), Some(film(603)));
        assert_eq!(Titul::film_tmdb("abc"), None);
        assert_eq!(
            Titul::diel_tmdb("77", 1, 2),
            Some(Titul::Ciel(Ciel::Diel { serial: Identifikatory::tmdb(77), sezona: 1, cislo: 2 }))
        );
        assert_eq!(Titul::zo_suboru("Matrix (1999) {tmdb-603}.mkv"), Some(film(603)));
        assert!(matches!(Titul::zo_suboru("Matrix (1999).mkv"), Some(Titul::Subor(_))));
        assert_eq!(Titul::zo_suboru("Dovolenka.mp4"), None);
        let mut s = skuska("katalog", Some(1_796_472_000));
        s.s.pouzi(Nastavenie::platne(60, ADRESA, TOKEN).unwrap());
        hlas(
            &mut s,
            Titul::zo_suboru("Matrix.1999.1080p.x265.mkv").unwrap(),
            Akcia::Start,
            0.0,
            1_796_472_000,
        );
        hlas(
            &mut s,
            Titul::zo_suboru("Matrix.1999.1080p.x265.mkv").unwrap(),
            Akcia::Stop,
            97.0,
            1_796_472_900,
        );
        hlas(&mut s, Titul::zo_suboru("Seriál (2019) S01E02.mkv").unwrap(), Akcia::Start, 0.0, 1_796_473_000);
        let prijate = s.sluzba.prijate.lock().unwrap().clone();
        let hladania = prijate.iter().filter(|r| r.contains("/search")).count();
        assert_eq!(hladania, 2, "meno sa v katalógu hľadá raz: {prijate:?}");
        let scrobble: Vec<&String> = prijate.iter().filter(|r| r.contains("/scrobble")).collect();
        assert!(
            scrobble[0].contains(r#""tmdb":603"#) && scrobble[1].contains(r#""tmdb":603"#),
            "{scrobble:?}"
        );
        assert!(
            scrobble[2].contains(r#""tmdb":77"#)
                && scrobble[2].contains(r#""episode":{"season":1,"number":2}"#)
        );
        let mut k = Klient::novy(ADRESA, Some(TOKEN), Box::new(s.sluzba.clone())).unwrap();
        let bez_roku = Rozpoznany { nazov: "Matrix".into(), ..Rozpoznany::default() };
        assert_eq!(vyhladaj_v_katalogu(&mut k, &bez_roku).unwrap(), None, "dve zhody – nič");
        let _ = std::fs::remove_dir_all(s.karta.parent().unwrap().parent().unwrap());
    }
}
