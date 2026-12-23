//! **Zdroj HTTP `Range`** – súbor na serveri ako [`ZdrojBajtov`] (RFC 9110 §14 čítanie od pozície, §13.1.5
//! `If-Range`, §15.3.7 odpoveď 206, §15.5.17 odpoveď 416).
//!
//! - Súbor sa číta po **blokoch** (predvolene 1 MiB); posledné bloky ostávajú v pamäti (LRU), aby skok späť
//!   o kúsok (index MP4, hlavičky Matroska) nešiel znova na sieť.
//! - **Súvislé čítanie pokračuje tým istým spojením** (prvá požiadavka `bytes=0-` na celý súbor) – nová
//!   požiadavka len pri skoku.
//! - **H169 – skok bez novej výmeny TLS:** po skoku ide požiadavka na **úsek** `bytes=od-po`
//!   ([`VolbyRozsahu::usek`], pri súvislom čítaní sa zdvojnásobuje až po [`VolbyRozsahu::najviac_usek`]). Telo úseku
//!   sa prečíta celé, spojenie sa vráti do bazéna (`orchidea_siet::bazen`) a ďalšia požiadavka ide po ňom; pri skoku
//!   z rozčítaného úseku sa zvyšok do [`ZAHODIT_NAJVIAC`] dočíta (spojenie ostane), väčší sa zavrie. Denník 02
//!   9. 12. (film S3 20:55:55): 57 požiadaviek pri otváraní = 57 nových spojení TLS, 0 znova použitých.
//! - **Prerušené spojenie** sa obnoví od posledného prijatého bajtu (nie od začiatku bloku), najviac
//!   [`VolbyRozsahu::pokusov`] razy s predlžujúcou sa prestávkou; chyba 5xx, 408 a 429 tiež.
//! - **Zmena súboru na serveri** sa rozpozná: silná značka verzie (`ETag`) ide v poli `If-Range` (server, ktorého
//!   súbor sa zmenil, pošle celý súbor 200 namiesto 206) a celková dĺžka v `Content-Range` sa musí zhodovať.
//! - **Vypršaná podpísaná adresa** (401, 403, 410): zdroj nastaví [`Ovladanie::treba_novu_adresu`] a počká
//!   najviac [`VolbyRozsahu::cakanie_na_adresu`] na novú adresu ([`Ovladanie::vymen`] – klient S3 si vypýta
//!   nový plán). Súbor sa neotvára znova – čítanie pokračuje tam, kde bolo.
//! - **H381 – server, ktorý na prvú požiadavku pošle 200** (filmy IPTV Xtream, 23. 12. [F]: `S3: priamy prúd bez
//!   čítania od pozície (stav 200)`; RFC 9110 §14.2: server smie `Range` ignorovať a poslať celý súbor). Odpoveď 200
//!   s `Content-Length` sa použije ako prúd od bajtu 0 (žiadne spojenie navyše) a **pri prvom skoku** sa skúsi
//!   `Range` od tej pozície ([`CitanieOdPozicie`]): 206 → ďalej s rozsahmi ako doteraz (server vie `Range` len od
//!   nenulovej pozície); znova 200 → server `Range` nevie – **len postupne**: dopredu sa bajty preskočia tým istým
//!   spojením (najviac [`VolbyRozsahu::preskocit_najviac`]), späť nové spojenie od 0 a preskočenie; ďalší skok je
//!   chyba [`NEDOVOLUJE_PRETACANIE`] (čítanie pokračuje tam, kde bolo – prehrávač pretáčanie vopred odmietne).

use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::zdroj::ZdrojBajtov;

/// Rozsah bajtov odpovede 206 (pole `Content-Range: bytes prvý-posledný/celkom`, RFC 9110 §14.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RozsahObsahu {
    pub od: u64,
    /// posledný bajt (vrátane)
    pub po: u64,
    /// celková dĺžka súboru (`*` = neznáma)
    pub celkom: Option<u64>,
}

/// Rozloží hodnotu poľa `Content-Range` (len jednotka `bytes` a úplný rozsah, nie `*/dĺžka` odpovede 416).
pub fn rozober_rozsah(t: &str) -> Option<RozsahObsahu> {
    let (jednotka, z) = t.trim().split_once(' ')?;
    if !jednotka.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (r, celkom) = z.trim().split_once('/')?;
    let (od, po) = r.split_once('-')?;
    let cislo = |s: &str| {
        let s = s.trim();
        (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u64>().ok())?
    };
    let (od, po) = (cislo(od)?, cislo(po)?);
    let celkom = if celkom.trim() == "*" { None } else { Some(cislo(celkom)?) };
    (od <= po && celkom.is_none_or(|c| po < c)).then_some(RozsahObsahu { od, po, celkom })
}

/// Odpoveď servera na požiadavku od pozície.
pub struct OdpovedRozsahu {
    /// stavový kód HTTP (206, 200, 416, 403 …)
    pub stav: u16,
    /// pole `Content-Range`
    pub rozsah: Option<RozsahObsahu>,
    /// pole `Content-Length`
    pub dlzka_tela: Option<u64>,
    /// silná značka verzie (`ETag` bez `W/`); slabá sa v `If-Range` použiť nesmie (RFC 9110 §13.1.5)
    pub znacka: Option<String>,
    /// **H381:** pole `Accept-Ranges` (RFC 9110 §14.3) – len krátke slovo (`bytes`, `none`), iné `None`
    pub prijima_rozsahy: Option<String>,
    pub telo: Box<dyn Read + Send>,
}

impl std::fmt::Debug for OdpovedRozsahu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OdpovedRozsahu({}, {:?}, telo {:?} B)", self.stav, self.rozsah, self.dlzka_tela)
    }
}

/// Otvorenie požiadavky na súbor od bajtu `od` do konca (`Range: bytes=od-`), s poľom `If-Range: znacka`, ak je
/// zadaná. Chybový stav servera nie je chyba otvárača – vráti sa ako [`OdpovedRozsahu::stav`]; chyba siete áno.
pub trait Otvarac: Send + Sync {
    fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu>;

    /// **H169:** požiadavka na úsek `od..=po` (`Range: bytes=od-po`) – celé telo sa dá prečítať a spojenie ostane na
    /// ďalšiu požiadavku. Predvolene celý zvyšok súboru ([`Otvarac::otvor`]); server, ktorý koniec úseku nedodrží,
    /// pošle viac – zdroj si vezme len to, čo potrebuje.
    fn otvor_usek(&self, od: u64, po: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
        let _ = po;
        self.otvor(od, znacka)
    }
}

/// **H169:** najviac bajtov zvyšku úseku, ktoré sa pri skoku dočítajú, aby spojenie ostalo (inak sa zavrie).
pub const ZAHODIT_NAJVIAC: u64 = 128 << 10;

/// **H381:** chyba skoku v zdroji, ktorý nečíta od pozície (server `Range` nevie) – text pre denník a prehrávač.
pub const NEDOVOLUJE_PRETACANIE: &str =
    "tento zdroj nedovoľuje pretáčanie (server nečíta od pozície – Range)";

/// **H381:** ako server číta od pozície (RFC 9110 §14) – zistené z prvej odpovede a z prvého skoku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CitanieOdPozicie {
    /// prvá odpoveď 206 – rozsahy fungujú
    Ano = 0,
    /// prvá odpoveď 200 (celý súbor), ešte sa neskákalo
    Nezname = 1,
    /// prvá odpoveď 200, od nenulovej pozície 206 (server na `bytes=0-` posiela celý súbor)
    LenOdNenulovej = 2,
    /// server `Range` nevie (200 aj od nenulovej pozície) – len postupné čítanie
    Nie = 3,
}

impl CitanieOdPozicie {
    fn z_u8(v: u8) -> CitanieOdPozicie {
        match v {
            0 => CitanieOdPozicie::Ano,
            1 => CitanieOdPozicie::Nezname,
            2 => CitanieOdPozicie::LenOdNenulovej,
            _ => CitanieOdPozicie::Nie,
        }
    }

    /// Slovo do denníka (`range=…`).
    pub fn slovo(self) -> &'static str {
        match self {
            CitanieOdPozicie::Ano => "ano",
            CitanieOdPozicie::Nezname => "neoverene",
            CitanieOdPozicie::LenOdNenulovej => "len_od_nenulovej",
            CitanieOdPozicie::Nie => "nie",
        }
    }
}

/// Nastavenie zdroja.
#[derive(Debug, Clone, Copy)]
pub struct VolbyRozsahu {
    /// veľkosť bloku čítania (B)
    pub blok: u64,
    /// najviac blokov v pamäti
    pub blokov: usize,
    /// najviac pokusov o jeden úsek (spojenie, chyba 5xx)
    pub pokusov: u32,
    /// prestávka pred prvým opakovaním (ďalšie dvojnásobné)
    pub prestavka: Duration,
    /// ako dlho čakať na novú adresu po vypršaní podpísanej (0 = hneď chyba)
    pub cakanie_na_adresu: Duration,
    /// **H169:** najmenší úsek požiadavky po skoku (B; 0 = vždy celý zvyšok súboru `bytes=od-` ako predtým). Úsek
    /// pokryje aj celé čítanie volajúceho (okno čítačky kontajnera 4 MiB = jedna požiadavka, prečíta sa celá).
    pub usek: u64,
    /// H169: najväčší úsek pri súvislom čítaní (úsek sa po každom dočítanom zdvojnásobí)
    pub najviac_usek: u64,
    /// **H381:** zdroj bez `Range` – najviac bajtov, ktoré sa pri skoku preskočia čítaním (dopredu tým istým
    /// spojením, späť od 0 novým); ďalší skok = [`NEDOVOLUJE_PRETACANIE`]
    pub preskocit_najviac: u64,
}

impl Default for VolbyRozsahu {
    fn default() -> Self {
        VolbyRozsahu {
            blok: 1 << 20,
            blokov: 8,
            pokusov: 4,
            prestavka: Duration::from_millis(250),
            cakanie_na_adresu: Duration::ZERO,
            usek: 1 << 20,
            najviac_usek: 64 << 20,
            // ≈ 5 s pri 50 Mb/s – dlhšie čakanie by bolo horšie ako jasná hláška
            preskocit_najviac: 32 << 20,
        }
    }
}

/// Počty pre zberač a ladenie (žiadne adresy).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Statistika {
    /// prijaté bajty tela
    pub bajtov: u64,
    /// odoslané požiadavky
    pub poziadaviek: u64,
    /// opakovania po chybe spojenia alebo servera
    pub opakovani: u64,
    /// výmeny adresy po vypršaní
    pub vymen: u64,
}

struct Spolocne {
    otvarac: Mutex<Arc<dyn Otvarac>>,
    zmena: Condvar,
    treba_adresu: AtomicBool,
    bajtov: AtomicU64,
    poziadaviek: AtomicU64,
    opakovani: AtomicU64,
    vymen: AtomicU64,
    /// H175 d4: server na úsek `bytes=od-po` odpovedal 200 – ďalej len `bytes=od-` (ako pred H169)
    bez_usekov: AtomicBool,
    /// H381: [`CitanieOdPozicie`] ako číslo
    citanie: AtomicU8,
    /// H381: stav prvej odpovede a pole `Accept-Ranges` (pre denník)
    prva: OnceLock<(u16, Option<String>)>,
}

impl Spolocne {
    fn otvarac(&self) -> MutexGuard<'_, Arc<dyn Otvarac>> {
        self.otvarac.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn citanie(&self) -> CitanieOdPozicie {
        CitanieOdPozicie::z_u8(self.citanie.load(Ordering::Acquire))
    }

    fn nastav_citanie(&self, c: CitanieOdPozicie) {
        self.citanie.store(c as u8, Ordering::Release);
    }
}

/// Ovládanie zdroja z iného vlákna: výmena vypršanej adresy a počty.
#[derive(Clone)]
pub struct Ovladanie(Arc<Spolocne>);

impl std::fmt::Debug for Ovladanie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ovladanie(treba adresu {}, {:?})", self.treba_novu_adresu(), self.statistika())
    }
}

impl Ovladanie {
    /// Server odmietol podpísanú adresu (vypršala) – klient má vypýtať nový plán a zavolať [`Ovladanie::vymen`].
    pub fn treba_novu_adresu(&self) -> bool {
        self.0.treba_adresu.load(Ordering::Acquire)
    }

    /// Nová adresa toho istého súboru (napr. z nového plánu S3); čítanie pokračuje od tej istej pozície.
    pub fn vymen(&self, otvarac: Arc<dyn Otvarac>) {
        let mut o = self.0.otvarac();
        *o = otvarac;
        self.0.treba_adresu.store(false, Ordering::Release);
        self.0.vymen.fetch_add(1, Ordering::Relaxed);
        drop(o);
        self.0.zmena.notify_all();
    }

    pub fn statistika(&self) -> Statistika {
        Statistika {
            bajtov: self.0.bajtov.load(Ordering::Relaxed),
            poziadaviek: self.0.poziadaviek.load(Ordering::Relaxed),
            opakovani: self.0.opakovani.load(Ordering::Relaxed),
            vymen: self.0.vymen.load(Ordering::Relaxed),
        }
    }

    /// **H381:** ako server číta od pozície (doteraz zistené).
    pub fn citanie_od_pozicie(&self) -> CitanieOdPozicie {
        self.0.citanie()
    }

    /// **H381:** zdroj nedovoľuje pretáčanie (server `Range` nevie) – prehrávač posun vopred odmietne.
    pub fn bez_pretacania(&self) -> bool {
        self.0.citanie() == CitanieOdPozicie::Nie
    }

    /// **H381:** polia denníka o zdroji – `prva_odpoved=200 accept_ranges=bytes range=len_od_nenulovej` (bez adresy).
    pub fn opis_zdroja(&self) -> String {
        let (stav, prijima) = self.0.prva.get().cloned().unwrap_or((0, None));
        format!(
            "prva_odpoved={stav} accept_ranges={} range={}",
            prijima.as_deref().unwrap_or("-"),
            self.0.citanie().slovo()
        )
    }
}

/// Výsledok otvorenia adresy.
#[derive(Debug)]
pub enum Otvorenie {
    /// Server číta od pozície a dĺžka je známa – súbor s posunom.
    Rozsah(ZdrojRozsahu),
    /// Server poslal celý súbor (200) alebo neznámu dĺžku – volajúci rozhodne (malý súbor do pamäte, inak živý
    /// prúd bez posunu).
    BezRozsahu(OdpovedRozsahu),
}

struct Stav {
    /// bloky (začiatok, obsah); posledný = naposledy použitý
    bloky: Vec<(u64, Arc<[u8]>)>,
    /// otvorené spojenie a pozícia, kde pokračuje
    prud: Option<Prud>,
    /// H169: kde skončil posledný dočítaný úsek (súvislé čítanie → väčší ďalší úsek) a jeho veľkosť
    dalej: Option<(u64, u64)>,
}

/// Telo odpovede: začiatok, pozícia, kde čítanie pokračuje, a koniec tela (bez neho).
struct Prud {
    od: u64,
    poz: u64,
    koniec: u64,
    /// H169: server dodržal úsek (koniec pred koncom súboru) – zvyšok sa smie dočítať, spojenie ostane
    usek: bool,
    telo: Box<dyn Read + Send>,
}

impl Prud {
    /// H169: telo dočítané po koniec – jedno čítanie navyše vráti 0 a spojenie ide do bazéna (chyba nevadí).
    fn dokonci(mut self) {
        let _ = self.telo.read(&mut [0u8; 1]);
    }

    /// H169: skok z rozčítaného tela – krátky zvyšok úseku dočítať (spojenie ostane), inak zavrieť.
    fn opusti(mut self) {
        let zvysok = self.koniec.saturating_sub(self.poz);
        if self.usek && zvysok <= ZAHODIT_NAJVIAC {
            let _ = std::io::copy(&mut (&mut self.telo).take(zvysok), &mut std::io::sink());
            self.dokonci();
        }
    }
}

/// Súbor na serveri s čítaním od pozície.
pub struct ZdrojRozsahu {
    dlzka: u64,
    znacka: Option<String>,
    volby: VolbyRozsahu,
    sp: Arc<Spolocne>,
    stav: Mutex<Stav>,
}

impl std::fmt::Debug for ZdrojRozsahu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZdrojRozsahu({} B, značka {})", self.dlzka, self.znacka.is_some())
    }
}

/// Server odmietol adresu (podpis vypršal alebo neplatí).
pub(crate) fn odmietnuta(stav: u16) -> bool {
    matches!(stav, 401 | 403 | 410)
}

/// Prechodná chyba servera – oplatí sa zopakovať.
fn prechodna(stav: u16) -> bool {
    matches!(stav, 408 | 429) || (500..600).contains(&stav)
}

fn chyba_stavu(stav: u16) -> Chyba {
    Chyba::VstupVystup(format!("sieť: server odpovedal {stav}"))
}

impl ZdrojRozsahu {
    /// Otvorí adresu: prvá požiadavka od bajtu 0 zistí dĺžku a značku verzie; jej spojenie sa použije pre prvé
    /// čítanie.
    pub fn otvor(otvarac: Arc<dyn Otvarac>, volby: VolbyRozsahu) -> Vysledok<Otvorenie> {
        let volby = VolbyRozsahu { blok: volby.blok.max(4096), blokov: volby.blokov.max(2), ..volby };
        let sp = Arc::new(Spolocne {
            otvarac: Mutex::new(otvarac),
            zmena: Condvar::new(),
            treba_adresu: AtomicBool::new(false),
            bajtov: AtomicU64::new(0),
            poziadaviek: AtomicU64::new(0),
            opakovani: AtomicU64::new(0),
            vymen: AtomicU64::new(0),
            bez_usekov: AtomicBool::new(false),
            citanie: AtomicU8::new(CitanieOdPozicie::Ano as u8),
            prva: OnceLock::new(),
        });
        let mut pokus = 0;
        let o = loop {
            sp.poziadaviek.fetch_add(1, Ordering::Relaxed);
            let otvarac = sp.otvarac().clone();
            match otvarac.otvor(0, None) {
                Ok(o) if prechodna(o.stav) && pokus + 1 < volby.pokusov => {}
                Ok(o) => break o,
                Err(e) if pokus + 1 >= volby.pokusov => return Err(e),
                Err(_) => {}
            }
            sp.opakovani.fetch_add(1, Ordering::Relaxed);
            orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52
            std::thread::sleep(volby.prestavka * (1 << pokus.min(4)));
            pokus += 1;
        };
        let _ = sp.prva.set((o.stav, o.prijima_rozsahy.clone()));
        let zdroj = |dlzka: u64, koniec: u64, o: OdpovedRozsahu, sp: Arc<Spolocne>| ZdrojRozsahu {
            dlzka,
            znacka: o.znacka.clone(),
            volby,
            sp,
            stav: Mutex::new(Stav {
                bloky: Vec::new(),
                prud: Some(Prud { od: 0, poz: 0, koniec, usek: false, telo: o.telo }),
                dalej: None,
            }),
        };
        match o.stav {
            206 => {
                let r = o
                    .rozsah
                    .ok_or_else(|| Chyba::PoskodeneData("sieť: odpoveď 206 bez Content-Range".into()))?;
                let Some(dlzka) = r.celkom else { return Ok(Otvorenie::BezRozsahu(o)) };
                if r.od != 0 {
                    return Err(Chyba::PoskodeneData(format!(
                        "sieť: server vrátil rozsah od {} namiesto od 0",
                        r.od
                    )));
                }
                Ok(Otvorenie::Rozsah(zdroj(dlzka, r.po.saturating_add(1), o, sp)))
            }
            // **H381:** celý súbor so známou dĺžkou – telo je prúd od bajtu 0 (žiadne spojenie navyše); či server
            // vie `Range`, ukáže prvý skok ([`CitanieOdPozicie::Nezname`])
            200 => match o.dlzka_tela {
                Some(0) => Err(Chyba::Chybajuce("sieť: súbor na serveri je prázdny".into())),
                Some(dlzka) => {
                    sp.nastav_citanie(CitanieOdPozicie::Nezname);
                    Ok(Otvorenie::Rozsah(zdroj(dlzka, dlzka, o, sp)))
                }
                None => Ok(Otvorenie::BezRozsahu(o)),
            },
            // prázdny súbor: rozsah od 0 nemožno splniť
            416 => Err(Chyba::Chybajuce("sieť: súbor na serveri je prázdny".into())),
            s if odmietnuta(s) => Err(Chyba::VstupVystup(format!(
                "sieť: server adresu odmietol ({s}) – podpísaná adresa vypršala alebo neplatí"
            ))),
            s => Err(chyba_stavu(s)),
        }
    }

    /// Ovládanie (výmena adresy, počty) pre iné vlákno.
    pub fn ovladanie(&self) -> Ovladanie {
        Ovladanie(self.sp.clone())
    }

    /// Silná značka verzie súboru (`ETag`), ak ju server poslal.
    pub fn znacka(&self) -> Option<&str> {
        self.znacka.as_deref()
    }

    /// Počká na novú adresu po odmietnutí; `false` = neprišla.
    fn cakaj_na_adresu(&self) -> bool {
        if self.volby.cakanie_na_adresu.is_zero() {
            return false;
        }
        self.sp.treba_adresu.store(true, Ordering::Release);
        let g = self.sp.otvarac();
        let (_g, cas) = self
            .sp
            .zmena
            .wait_timeout_while(g, self.volby.cakanie_na_adresu, |_| {
                self.sp.treba_adresu.load(Ordering::Acquire)
            })
            .unwrap_or_else(|e| e.into_inner());
        !cas.timed_out()
    }

    /// Nová požiadavka od `od` (H169: úsek najviac `usek` B, 0 = celý zvyšok) s kontrolou, že ide o ten istý súbor.
    fn ziadaj(&self, od: u64, usek: u64) -> Vysledok<Prud> {
        let mut pokus = 0u32;
        let mut vymen = 0u32;
        let mut po = if usek == 0 || self.sp.bez_usekov.load(Ordering::Relaxed) {
            None
        } else {
            Some(od.saturating_add(usek - 1).min(self.dlzka - 1))
        };
        loop {
            self.sp.poziadaviek.fetch_add(1, Ordering::Relaxed);
            let otvarac = self.sp.otvarac().clone();
            let odpoved = match po {
                Some(po) => otvarac.otvor_usek(od, po, self.znacka.as_deref()),
                None => otvarac.otvor(od, self.znacka.as_deref()),
            };
            let chyba = match odpoved {
                Ok(o) if o.stav == 206 => {
                    let r = o
                        .rozsah
                        .ok_or_else(|| Chyba::PoskodeneData("sieť: odpoveď 206 bez Content-Range".into()))?;
                    if r.od != od {
                        return Err(Chyba::PoskodeneData(format!(
                            "sieť: server vrátil rozsah od {} namiesto od {od}",
                            r.od
                        )));
                    }
                    let ina_dlzka = r.celkom.is_some_and(|c| c != self.dlzka);
                    let ina_znacka = matches!((&self.znacka, &o.znacka), (Some(a), Some(b)) if a != b);
                    if ina_dlzka || ina_znacka {
                        return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
                    }
                    let koniec = r.po.saturating_add(1).min(self.dlzka);
                    // H381: prvá odpoveď bola 200 – server vie `Range` len od nenulovej pozície
                    if self.sp.citanie() == CitanieOdPozicie::Nezname {
                        self.sp.nastav_citanie(CitanieOdPozicie::LenOdNenulovej);
                    }
                    return Ok(Prud { od, poz: od, koniec, usek: koniec < self.dlzka, telo: o.telo });
                }
                // **H381:** od bajtu 0 je celý súbor (200) to isté ako rozsah od 0 – server, ktorý na `bytes=0-…`
                // posiela 200 a od nenulovej pozície 206 (rovnaká dĺžka a značka = ten istý súbor)
                Ok(o)
                    if o.stav == 200
                        && od == 0
                        && o.dlzka_tela == Some(self.dlzka)
                        && (self.znacka.is_none() || o.znacka == self.znacka) =>
                {
                    return Ok(Prud { od: 0, poz: 0, koniec: self.dlzka, usek: false, telo: o.telo });
                }
                // **H175 d4:** server vie len `bytes=od-` (na úsek celý súbor 200) – hneď znova bez úseku a ďalej už
                // len tak; 200 aj potom = zmena súboru alebo koniec čítania od pozície (nižšie)
                Ok(o) if o.stav == 200 && po.is_some() => {
                    drop(o);
                    self.sp.bez_usekov.store(true, Ordering::Relaxed);
                    po = None;
                    continue;
                }
                // **H381:** prvá odpoveď 200 a od nenulovej pozície znova 200 – server `Range` nevie: telo je celý
                // súbor od 0, ďalej len postupne ([`ZdrojRozsahu::postupne`]); iná dĺžka = iný súbor
                Ok(o) if o.stav == 200 && self.sp.citanie() == CitanieOdPozicie::Nezname => {
                    if o.dlzka_tela.is_some_and(|d| d != self.dlzka) {
                        return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
                    }
                    self.sp.nastav_citanie(CitanieOdPozicie::Nie);
                    return Ok(Prud { od: 0, poz: 0, koniec: self.dlzka, usek: false, telo: o.telo });
                }
                // `If-Range` nesedí (súbor sa zmenil) alebo server prestal čítať od pozície
                Ok(o) if o.stav == 200 => {
                    return Err(Chyba::PoskodeneData(if self.znacka.is_some() {
                        "sieť: súbor sa na serveri zmenil".into()
                    } else {
                        "sieť: server prestal čítať od pozície (Range)".into()
                    }));
                }
                Ok(o) if o.stav == 416 => {
                    return Err(Chyba::MimoRozsahu(format!("sieť: pozícia {od} je za koncom súboru")));
                }
                Ok(o) if odmietnuta(o.stav) => {
                    vymen += 1;
                    if vymen <= 3 && self.cakaj_na_adresu() {
                        continue;
                    }
                    return Err(Chyba::VstupVystup(format!(
                        "sieť: server adresu odmietol ({}) – podpísaná adresa vypršala, treba nový plán",
                        o.stav
                    )));
                }
                Ok(o) if prechodna(o.stav) => chyba_stavu(o.stav),
                Ok(o) => return Err(chyba_stavu(o.stav)),
                Err(e) => e,
            };
            pokus += 1;
            if pokus >= self.volby.pokusov {
                return Err(chyba);
            }
            self.sp.opakovani.fetch_add(1, Ordering::Relaxed);
            orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52
            std::thread::sleep(self.volby.prestavka * (1 << (pokus - 1).min(4)));
        }
    }

    /// **H381 – server `Range` nevie:** prúd na pozíciu `poz` – dopredu preskočením bajtov toho istého spojenia,
    /// inak (späť, za koncom tela) novým spojením od 0 a preskočením; obe najviac [`VolbyRozsahu::preskocit_najviac`].
    /// Väčší skok = [`NEDOVOLUJE_PRETACANIE`] a otvorené spojenie ostane, ako bolo (čítanie pokračuje). Chyba siete
    /// pri preskakovaní spojenie zahodí (volajúci skúsi znova od 0).
    fn postupne(&self, s: &mut Stav, poz: u64) -> Vysledok<()> {
        let najviac = self.volby.preskocit_najviac;
        let dopredu =
            s.prud.as_ref().is_some_and(|p| p.poz <= poz && poz < p.koniec && poz - p.poz <= najviac);
        if !dopredu {
            if poz > najviac {
                return Err(Chyba::Chybajuce(format!("sieť: {NEDOVOLUJE_PRETACANIE}")));
            }
            s.prud = None;
            self.sp.poziadaviek.fetch_add(1, Ordering::Relaxed);
            let otvarac = self.sp.otvarac().clone();
            let o = otvarac.otvor(0, None)?;
            let od = match (o.stav, o.rozsah) {
                (200, _) => 0,
                (206, Some(r)) if r.celkom.is_none_or(|c| c == self.dlzka) => r.od,
                (stav, _) if odmietnuta(stav) => {
                    return Err(Chyba::VstupVystup(format!("sieť: server adresu odmietol ({stav})")));
                }
                (stav, _) => return Err(chyba_stavu(stav)),
            };
            if o.stav == 200 && o.dlzka_tela.is_some_and(|d| d != self.dlzka) {
                return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
            }
            if od > poz {
                return Err(Chyba::PoskodeneData(format!(
                    "sieť: server vrátil rozsah od {od} namiesto od 0"
                )));
            }
            s.prud = Some(Prud { od, poz: od, koniec: self.dlzka, usek: false, telo: o.telo });
        }
        let Some(p) = s.prud.as_mut() else { return Ok(()) };
        let n = poz - p.poz;
        let k = std::io::copy(&mut (&mut p.telo).take(n), &mut std::io::sink());
        let k = match k {
            Ok(k) => k,
            Err(e) => {
                s.prud = None;
                return Err(Chyba::VstupVystup(format!("sieť: {e}")));
            }
        };
        p.poz += k;
        self.sp.bajtov.fetch_add(k, Ordering::Relaxed);
        if k < n {
            s.prud = None;
            return Err(Chyba::VstupVystup(format!("sieť: spojenie skončilo pri bajte {}", poz - (n - k))));
        }
        Ok(())
    }

    /// Blok od `zaciatok`; `potreba_do` = kam siaha čítanie volajúceho (H169: veľkosť úseku po skoku).
    fn blok(&self, s: &mut Stav, zaciatok: u64, potreba_do: u64) -> Vysledok<Arc<[u8]>> {
        if let Some(i) = s.bloky.iter().position(|(z, _)| *z == zaciatok) {
            let b = s.bloky.remove(i);
            let d = b.1.clone();
            s.bloky.push(b);
            return Ok(d);
        }
        let n = self.volby.blok.min(self.dlzka.saturating_sub(zaciatok)) as usize;
        let mut d = vec![0u8; n];
        let mut hotovo = 0;
        let mut zlyhani = 0u32;
        while hotovo < n {
            let poz = zaciatok + hotovo as u64;
            let mimo = |s: &Stav| s.prud.as_ref().is_none_or(|p| p.poz != poz || p.poz >= p.koniec);
            // H381: server `Range` nevie – preskočenie tým istým spojením alebo nové od 0 (chyba = prúd ostáva)
            if mimo(s) && self.sp.citanie() == CitanieOdPozicie::Nie {
                match self.postupne(s, poz) {
                    Ok(()) => {}
                    Err(e) if e.to_string().contains(NEDOVOLUJE_PRETACANIE) => return Err(e),
                    Err(e) => {
                        zlyhani += 1;
                        if zlyhani >= self.volby.pokusov {
                            return Err(e);
                        }
                        self.sp.opakovani.fetch_add(1, Ordering::Relaxed);
                        orchidea_siet::odolnost::zapocitaj_opakovanie();
                        std::thread::sleep(self.volby.prestavka * (1 << (zlyhani - 1).min(4)));
                        continue;
                    }
                }
            } else if mimo(s) {
                // H169: súvislé čítanie za dočítaným úsekom → dvojnásobný úsek; skok → úsek od začiatku
                let usek = match (s.prud.take(), s.dalej) {
                    (Some(p), _) if p.poz == poz => {
                        let u = p.koniec - p.od;
                        p.dokonci();
                        u
                    }
                    (Some(p), _) => {
                        p.opusti();
                        0
                    }
                    (None, Some((kde, u))) if kde == poz => u,
                    (None, _) => 0,
                };
                // celé bloky po koniec čítania volajúceho (okno čítačky) – úsek sa prečíta celý
                let potreba = potreba_do.saturating_sub(poz).div_ceil(self.volby.blok) * self.volby.blok;
                let najviac = self.volby.najviac_usek.max(self.volby.usek);
                let usek = if self.volby.usek == 0 {
                    0
                } else if usek == 0 {
                    potreba.clamp(self.volby.usek, najviac)
                } else {
                    usek.saturating_mul(2).max(potreba).clamp(self.volby.usek, najviac)
                };
                s.prud = Some(self.ziadaj(poz, usek)?);
                // H381: server práve ukázal, že `Range` nevie – telo je od 0, na `poz` sa preskočí (vetva vyššie)
                if mimo(s) {
                    continue;
                }
            }
            let Some(p) = s.prud.as_mut() else { continue };
            let k = (n - hotovo).min(usize::try_from(p.koniec - p.poz).unwrap_or(usize::MAX));
            let chyba = match p.telo.read(&mut d[hotovo..hotovo + k]) {
                Ok(0) => Chyba::VstupVystup(format!("sieť: spojenie skončilo pri bajte {poz}")),
                Ok(k) => {
                    hotovo += k;
                    p.poz += k as u64;
                    self.sp.bajtov.fetch_add(k as u64, Ordering::Relaxed);
                    zlyhani = 0;
                    // H169: úsek dočítaný – spojenie späť do bazéna hneď (nie až pri ďalšej požiadavke)
                    if p.poz >= p.koniec
                        && p.koniec < self.dlzka
                        && let Some(p) = s.prud.take()
                    {
                        s.dalej = Some((p.koniec, p.koniec - p.od));
                        p.dokonci();
                    }
                    continue;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => Chyba::VstupVystup(format!("sieť: {e}")),
            };
            // spojenie sa prerušilo – pokračuje sa od posledného prijatého bajtu novou požiadavkou
            s.prud = None;
            zlyhani += 1;
            if zlyhani >= self.volby.pokusov {
                return Err(chyba);
            }
            self.sp.opakovani.fetch_add(1, Ordering::Relaxed);
            orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52
            std::thread::sleep(self.volby.prestavka * (1 << (zlyhani - 1).min(4)));
        }
        let d: Arc<[u8]> = d.into();
        if s.bloky.len() >= self.volby.blokov {
            s.bloky.remove(0);
        }
        s.bloky.push((zaciatok, d.clone()));
        Ok(d)
    }
}

impl ZdrojBajtov for ZdrojRozsahu {
    fn dlzka(&self) -> u64 {
        self.dlzka
    }

    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        if pozicia >= self.dlzka || ciel.is_empty() {
            return Ok(0);
        }
        let mut s = self.stav.lock().unwrap_or_else(|e| e.into_inner());
        let mut hotovo = 0;
        while hotovo < ciel.len() && pozicia + (hotovo as u64) < self.dlzka {
            let p = pozicia + hotovo as u64;
            let z = p / self.volby.blok * self.volby.blok;
            let b = self.blok(&mut s, z, pozicia + ciel.len() as u64)?;
            let od = (p - z) as usize;
            let k = b.len().saturating_sub(od).min(ciel.len() - hotovo);
            if k == 0 {
                break;
            }
            ciel[hotovo..hotovo + k].copy_from_slice(&b[od..od + k]);
            hotovo += k;
        }
        Ok(hotovo)
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Skúšobný server v pamäti: súbor, značka verzie a naplánované poruchy.
    pub(crate) struct PametovyServer {
        pub data: Mutex<Vec<u8>>,
        pub znacka: Mutex<Option<String>>,
        /// po koľkých bajtoch tela sa každé spojenie preruší (0 = nikdy)
        pub prerusit_po: AtomicUsize,
        /// koľko nasledujúcich požiadaviek dostane 503
        pub chyby_503: AtomicUsize,
        /// všetky požiadavky dostanú 403 (vypršaná adresa)
        pub vyprsana: AtomicBool,
        /// server ignoruje Range (vždy 200)
        pub bez_rozsahu: AtomicBool,
        /// H381: na `bytes=0-` celý súbor 200, od nenulovej pozície 206
        pub cele_od_nuly: AtomicBool,
        pub poziadavky: Mutex<Vec<(u64, Option<String>)>>,
    }

    impl PametovyServer {
        pub(crate) fn novy(data: Vec<u8>, znacka: Option<&str>) -> Arc<PametovyServer> {
            Arc::new(PametovyServer {
                data: Mutex::new(data),
                znacka: Mutex::new(znacka.map(str::to_string)),
                prerusit_po: AtomicUsize::new(0),
                chyby_503: AtomicUsize::new(0),
                vyprsana: AtomicBool::new(false),
                bez_rozsahu: AtomicBool::new(false),
                cele_od_nuly: AtomicBool::new(false),
                poziadavky: Mutex::new(Vec::new()),
            })
        }
    }

    struct Prerusene {
        data: std::io::Cursor<Vec<u8>>,
        zostava: usize,
    }

    impl Read for Prerusene {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if self.zostava == 0 {
                return Err(std::io::Error::new(ErrorKind::ConnectionReset, "spojenie prerušené"));
            }
            let n = b.len().min(self.zostava).min(777);
            let k = self.data.read(&mut b[..n])?;
            self.zostava -= k;
            Ok(k)
        }
    }

    pub(crate) struct OtvaracServera(pub Arc<PametovyServer>);

    impl Otvarac for OtvaracServera {
        fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
            let s = &self.0;
            s.poziadavky.lock().unwrap().push((od, znacka.map(str::to_string)));
            let nic = |stav| OdpovedRozsahu {
                stav,
                rozsah: None,
                dlzka_tela: Some(0),
                znacka: None,
                prijima_rozsahy: None,
                telo: Box::new(std::io::empty()),
            };
            if s.vyprsana.load(Ordering::Acquire) {
                return Ok(nic(403));
            }
            if s.chyby_503.load(Ordering::Acquire) > 0 {
                s.chyby_503.fetch_sub(1, Ordering::AcqRel);
                return Ok(nic(503));
            }
            let data = s.data.lock().unwrap().clone();
            let moja = s.znacka.lock().unwrap().clone();
            let cele = s.bez_rozsahu.load(Ordering::Acquire)
                || (od == 0 && s.cele_od_nuly.load(Ordering::Acquire))
                || (znacka.is_some() && znacka != moja.as_deref());
            let dlzka = data.len() as u64;
            if !cele && od >= dlzka {
                return Ok(nic(416));
            }
            let (stav, od) = if cele { (200, 0) } else { (206, od) };
            let telo = data[od as usize..].to_vec();
            let n = telo.len();
            let po = s.prerusit_po.load(Ordering::Acquire);
            Ok(OdpovedRozsahu {
                stav,
                rozsah: (stav == 206).then_some(RozsahObsahu { od, po: dlzka - 1, celkom: Some(dlzka) }),
                dlzka_tela: Some(n as u64),
                znacka: moja,
                prijima_rozsahy: None,
                telo: Box::new(Prerusene {
                    data: std::io::Cursor::new(telo),
                    zostava: if po == 0 { n } else { po },
                }),
            })
        }
    }

    pub(crate) fn data(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
    }

    fn rychle() -> VolbyRozsahu {
        VolbyRozsahu { blok: 4096, blokov: 3, prestavka: Duration::from_millis(1), ..VolbyRozsahu::default() }
    }

    fn zdroj(s: &Arc<PametovyServer>, v: VolbyRozsahu) -> ZdrojRozsahu {
        match ZdrojRozsahu::otvor(Arc::new(OtvaracServera(s.clone())), v).unwrap() {
            Otvorenie::Rozsah(z) => z,
            Otvorenie::BezRozsahu(o) => panic!("čakal sa rozsah, prišlo {o:?}"),
        }
    }

    /// **H175 d4:** server, ktorý úsek `bytes=od-po` nevie (odpovie 200 s celým súborom), ale `bytes=od-` áno – čítanie
    /// po skoku ide ďalej bez úsekov ako pred H169, dáta sedia. Pred opravou: „server prestal čítať od pozície“.
    #[test]
    fn h175_server_bez_usekov() {
        struct LenOtvorene(Arc<PametovyServer>, Mutex<Vec<String>>);
        impl Otvarac for LenOtvorene {
            fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
                self.1.lock().unwrap().push(format!("{od}-"));
                OtvaracServera(self.0.clone()).otvor(od, znacka)
            }
            fn otvor_usek(&self, od: u64, po: u64, _: Option<&str>) -> Vysledok<OdpovedRozsahu> {
                self.1.lock().unwrap().push(format!("{od}-{po}"));
                let d = self.0.data.lock().unwrap().clone();
                Ok(OdpovedRozsahu {
                    stav: 200,
                    rozsah: None,
                    dlzka_tela: Some(d.len() as u64),
                    znacka: None,
                    prijima_rozsahy: None,
                    telo: Box::new(std::io::Cursor::new(d)),
                })
            }
        }
        let d = data(100_000);
        let s = PametovyServer::novy(d.clone(), Some("\"v1\""));
        let o = Arc::new(LenOtvorene(s, Mutex::new(Vec::new())));
        let z = match ZdrojRozsahu::otvor(o.clone(), rychle()).unwrap() {
            Otvorenie::Rozsah(z) => z,
            Otvorenie::BezRozsahu(o) => panic!("{o:?}"),
        };
        let mut b = vec![0u8; 3000];
        for p in [0u64, 50_000, 90_000, 10_000, 60_000] {
            z.citaj_presne(p, &mut b).unwrap();
            assert_eq!(b[..], d[p as usize..p as usize + 3000]);
        }
        let r = o.1.lock().unwrap().clone();
        assert_eq!(r.iter().filter(|x| !x.ends_with('-')).count(), 1, "úsek len raz: {r:?}");
    }

    #[test]
    fn content_range() {
        assert_eq!(
            rozober_rozsah("bytes 0-99/1000"),
            Some(RozsahObsahu { od: 0, po: 99, celkom: Some(1000) })
        );
        assert_eq!(rozober_rozsah("BYTES 5-5/*"), Some(RozsahObsahu { od: 5, po: 5, celkom: None }));
        for zle in
            ["bytes */1000", "bytes 9-3/10", "bytes 0-10/10", "items 0-1/2", "bytes 0-1", "bytes -1-2/3", ""]
        {
            assert_eq!(rozober_rozsah(zle), None, "{zle}");
        }
    }

    #[test]
    fn citanie_od_lubovolnej_pozicie() {
        let d = data(50_000);
        let s = PametovyServer::novy(d.clone(), Some("\"v1\""));
        let z = zdroj(&s, rychle());
        assert_eq!(z.dlzka(), 50_000);
        let mut r = 7u64;
        for _ in 0..300 {
            r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let p = (r >> 33) % 51_000;
            let n = ((r >> 13) % 9000) as usize;
            let mut b = vec![0u8; n];
            let k = z.citaj_na(p, &mut b).unwrap();
            let ocak = d.len().saturating_sub(p as usize).min(n);
            assert_eq!(k, ocak, "pozícia {p}");
            if k > 0 {
                assert_eq!(&b[..k], &d[p as usize..p as usize + k]);
            }
        }
        // každá požiadavka po prvej nesie If-Range so značkou
        let pz = s.poziadavky.lock().unwrap();
        assert!(pz.len() > 2);
        assert!(pz[1..].iter().all(|(_, z)| z.as_deref() == Some("\"v1\"")));
    }

    #[test]
    fn suvisle_citanie_jednym_spojenim() {
        let d = data(40_000);
        let s = PametovyServer::novy(d.clone(), None);
        let z = zdroj(&s, rychle());
        let mut v = Vec::new();
        let mut b = vec![0u8; 1500];
        loop {
            let k = z.citaj_na(v.len() as u64, &mut b).unwrap();
            if k == 0 {
                break;
            }
            v.extend_from_slice(&b[..k]);
        }
        assert_eq!(v, d);
        assert_eq!(s.poziadavky.lock().unwrap().len(), 1, "súvislé čítanie = jedna požiadavka");
        assert_eq!(z.ovladanie().statistika().bajtov, 40_000);
    }

    #[test]
    fn prerusene_spojenie_pokracuje_od_posledneho_bajtu() {
        let d = data(30_000);
        let s = PametovyServer::novy(d.clone(), Some("\"a\""));
        s.prerusit_po.store(5000, Ordering::Release);
        let z = zdroj(&s, rychle());
        let mut v = vec![0u8; 30_000];
        let mut hotovo = 0;
        while hotovo < v.len() {
            hotovo += z.citaj_na(hotovo as u64, &mut v[hotovo..]).unwrap();
        }
        assert_eq!(v, d);
        let pz = s.poziadavky.lock().unwrap();
        // 30 000 B po 5000 B = 6 spojení, každé pokračuje presne od konca predošlého
        let od: Vec<u64> = pz.iter().map(|p| p.0).collect();
        assert_eq!(od, vec![0, 5000, 10_000, 15_000, 20_000, 25_000]);
        assert_eq!(z.ovladanie().statistika().opakovani, 5);
    }

    #[test]
    fn chyba_503_sa_opakuje_a_potom_vzda() {
        let s = PametovyServer::novy(data(20_000), None);
        let z = zdroj(&s, rychle());
        s.chyby_503.store(2, Ordering::Release);
        let mut b = [0u8; 10];
        assert_eq!(z.citaj_na(15_000, &mut b).unwrap(), 10);
        s.chyby_503.store(100, Ordering::Release);
        let e = z.citaj_na(8_000, &mut b).unwrap_err();
        assert!(e.to_string().contains("503"), "{e}");
    }

    #[test]
    fn zmena_suboru_sa_rozpozna() {
        let s = PametovyServer::novy(data(20_000), Some("\"v1\""));
        let z = zdroj(&s, rychle());
        *s.znacka.lock().unwrap() = Some("\"v2\"".into());
        let mut b = [0u8; 10];
        let e = z.citaj_na(12_000, &mut b).unwrap_err();
        assert!(e.to_string().contains("zmenil"), "{e}");
        // bez značky: iná dĺžka
        let s = PametovyServer::novy(data(20_000), None);
        let z = zdroj(&s, rychle());
        *s.data.lock().unwrap() = data(25_000);
        let e = z.citaj_na(12_000, &mut b).unwrap_err();
        assert!(e.to_string().contains("zmenil"), "{e}");
    }

    /// **H381:** odpoveď 200 bez dĺžky (`Content-Length`) – zdroj sa neotvorí (volajúci rozhodne); 200 s dĺžkou 0 –
    /// prázdny súbor.
    #[test]
    fn server_bez_rozsahu_a_bez_dlzky() {
        struct BezDlzky(usize);
        impl Otvarac for BezDlzky {
            fn otvor(&self, _: u64, _: Option<&str>) -> Vysledok<OdpovedRozsahu> {
                Ok(OdpovedRozsahu {
                    stav: 200,
                    rozsah: None,
                    dlzka_tela: (self.0 == 0).then_some(0),
                    znacka: None,
                    prijima_rozsahy: Some("none".into()),
                    telo: Box::new(std::io::Cursor::new(data(self.0))),
                })
            }
        }
        match ZdrojRozsahu::otvor(Arc::new(BezDlzky(1000)), rychle()).unwrap() {
            Otvorenie::BezRozsahu(o) => assert_eq!((o.stav, o.dlzka_tela), (200, None)),
            Otvorenie::Rozsah(_) => panic!("bez dĺžky"),
        }
        let e = ZdrojRozsahu::otvor(Arc::new(BezDlzky(0)), rychle()).unwrap_err();
        assert!(e.to_string().contains("prázdny"), "{e}");
    }

    /// **H381 [F] (IPTV Xtream 23. 12.: `priamy prúd bez čítania od pozície (stav 200)`):** server na `bytes=0-`
    /// pošle celý súbor 200, od nenulovej pozície 206. Prvé telo je prúd od 0 (jedna požiadavka pri súvislom čítaní),
    /// prvý skok zistí, že `Range` funguje, a ďalej sa číta ako doteraz – aj skok späť na začiatok.
    #[test]
    fn h381_cely_subor_od_nuly_rozsah_inak() {
        let d = data(100_000);
        let s = PametovyServer::novy(d.clone(), Some("\"v1\""));
        s.cele_od_nuly.store(true, Ordering::Release);
        let z = zdroj(&s, rychle());
        let ovl = z.ovladanie();
        assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::Nezname);
        assert!(ovl.opis_zdroja().starts_with("prva_odpoved=200 "), "{}", ovl.opis_zdroja());
        let mut b = vec![0u8; 3000];
        for p in [0u64, 3000, 6000] {
            z.citaj_presne(p, &mut b).unwrap();
            assert_eq!(b[..], d[p as usize..p as usize + 3000]);
        }
        assert_eq!(s.poziadavky.lock().unwrap().len(), 1, "súvislé čítanie tým istým telom");
        for p in [70_000u64, 40_000, 0, 95_000, 20_000] {
            z.citaj_presne(p, &mut b).unwrap();
            assert_eq!(b[..], d[p as usize..p as usize + 3000], "pozícia {p}");
        }
        assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::LenOdNenulovej);
        assert!(!ovl.bez_pretacania());
        assert!(ovl.opis_zdroja().ends_with("range=len_od_nenulovej"), "{}", ovl.opis_zdroja());
    }

    /// **H381:** server `Range` nevie vôbec (vždy 200 s celým súborom). Prvý skok dopredu zistí „len postupne“ a
    /// bajty sa preskočia; skok späť = nové spojenie od 0 a preskočenie; skok za [`VolbyRozsahu::preskocit_najviac`]
    /// = jasná chyba a čítanie pokračuje tam, kde bolo (prúd ostal).
    #[test]
    fn h381_server_bez_rozsahu_len_postupne() {
        let d = data(200_000);
        let s = PametovyServer::novy(d.clone(), None);
        s.bez_rozsahu.store(true, Ordering::Release);
        let z = zdroj(&s, VolbyRozsahu { preskocit_najviac: 50_000, ..rychle() });
        let ovl = z.ovladanie();
        let mut b = vec![0u8; 3000];
        z.citaj_presne(0, &mut b).unwrap();
        assert_eq!(b[..], d[..3000]);
        // dopredu v limite: druhá požiadavka (200) prepne na postupné čítanie, telo od 0 sa preskočí
        z.citaj_presne(40_000, &mut b).unwrap();
        assert_eq!(b[..], d[40_000..43_000]);
        assert!(ovl.bez_pretacania());
        assert!(ovl.opis_zdroja().ends_with("range=nie"), "{}", ovl.opis_zdroja());
        let pred = s.poziadavky.lock().unwrap().len();
        // dopredu tým istým spojením (bez požiadavky)
        z.citaj_presne(80_000, &mut b).unwrap();
        assert_eq!(b[..], d[80_000..83_000]);
        assert_eq!(s.poziadavky.lock().unwrap().len(), pred, "preskočenie tým istým spojením");
        // ďaleko dopredu: chyba s jasnou hláškou, prúd ostal – súvislé čítanie ide ďalej
        let e = z.citaj_presne(190_000, &mut b).unwrap_err();
        assert!(e.to_string().contains(NEDOVOLUJE_PRETACANIE), "{e}");
        z.citaj_presne(90_000, &mut b).unwrap();
        assert_eq!(b[..], d[90_000..93_000]);
        assert_eq!(s.poziadavky.lock().unwrap().len(), pred, "chyba skoku nezavrela prúd");
        // späť do limitu: nové spojenie od 0
        z.citaj_presne(30_000, &mut b).unwrap();
        assert_eq!(b[..], d[30_000..33_000]);
        assert_eq!(s.poziadavky.lock().unwrap().len(), pred + 1);
        // späť za limit (blok nie je v pamäti): chyba, nie čítanie celého súboru
        z.citaj_presne(150_000, &mut b).unwrap_err();
        z.citaj_presne(60_000, &mut b).unwrap();
        let e = z.citaj_presne(54_000, &mut b).unwrap_err();
        assert!(e.to_string().contains("pretáčanie"), "{e}");
        // celý súbor postupne do konca
        let mut v = vec![0u8; 200_000 - 63_000];
        z.citaj_presne(63_000, &mut v).unwrap();
        assert!(v[..] == d[63_000..]);
    }

    /// **H381:** server bez `Range` a prerušené spojenie – pokračuje sa novým spojením od 0 a preskočením (v limite).
    #[test]
    fn h381_bez_rozsahu_prerusene_spojenie() {
        let d = data(30_000);
        let s = PametovyServer::novy(d.clone(), None);
        s.bez_rozsahu.store(true, Ordering::Release);
        s.prerusit_po.store(12_000, Ordering::Release);
        let z = zdroj(&s, rychle());
        // prerušené len prvé spojenie (každé by skončilo na tom istom bajte – bez `Range` sa ďalej nedá)
        s.prerusit_po.store(0, Ordering::Release);
        let mut v = vec![0u8; 20_000];
        // prvé telo sa preruší na 12 000 – druhé (200) prepne na postupné čítanie a preskočí 12 000 B, …
        z.citaj_presne(0, &mut v[..10_000]).unwrap();
        assert_eq!(v[..10_000], d[..10_000]);
        z.citaj_presne(10_000, &mut v[..11_000]).unwrap();
        assert_eq!(v[..11_000], d[10_000..21_000]);
        assert!(z.ovladanie().bez_pretacania());
    }

    #[test]
    fn vyprsana_adresa_bez_cakania_je_chyba() {
        let s = PametovyServer::novy(data(20_000), None);
        let z = zdroj(&s, rychle());
        s.vyprsana.store(true, Ordering::Release);
        let mut b = [0u8; 10];
        let e = z.citaj_na(12_000, &mut b).unwrap_err();
        assert!(e.to_string().contains("nový plán"), "{e}");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn vyprsana_adresa_sa_vymeni_a_citanie_pokracuje() {
        let d = data(20_000);
        let s = PametovyServer::novy(d.clone(), Some("\"x\""));
        let z = zdroj(&s, VolbyRozsahu { cakanie_na_adresu: Duration::from_secs(20), ..rychle() });
        let ovl = z.ovladanie();
        s.vyprsana.store(true, Ordering::Release);
        // „klient S3“: keď zdroj ohlási vypršanú adresu, vypýta nový plán a vymení otvárač
        let novy = PametovyServer::novy(d.clone(), Some("\"x\""));
        let n2 = novy.clone();
        let klient = std::thread::spawn(move || {
            while !ovl.treba_novu_adresu() {
                std::thread::sleep(Duration::from_millis(1));
            }
            ovl.vymen(Arc::new(OtvaracServera(n2)));
            ovl
        });
        let mut b = [0u8; 100];
        assert_eq!(z.citaj_na(12_000, &mut b).unwrap(), 100);
        assert_eq!(&b[..], &d[12_000..12_100]);
        let ovl = klient.join().unwrap();
        assert!(!ovl.treba_novu_adresu());
        assert_eq!(ovl.statistika().vymen, 1);
        // nový server dostal požiadavku od začiatku bloku s bajtom 12 000 (blok 4 KiB) a s tou istou značkou
        assert_eq!(novy.poziadavky.lock().unwrap()[0], (8192, Some("\"x\"".into())));
    }

    #[test]
    fn debug_nevypise_adresu_ani_obsah() {
        let s = PametovyServer::novy(data(5000), Some("\"tajne\""));
        let z = zdroj(&s, rychle());
        let t = format!("{z:?} {:?}", z.ovladanie());
        assert!(!t.contains("tajne"), "{t}");
    }
}
