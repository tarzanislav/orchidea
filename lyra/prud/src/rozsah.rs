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
//! - **H395 – server, ktorý na prvú požiadavku pošle 200 bez dĺžky** (filmy IPTV 23. 12. [F]: `priamy prúd bez dĺžky
//!   súboru a bez čítania od pozície (stav 200, accept_ranges=-)`; telo po kúskoch `Transfer-Encoding: chunked` alebo
//!   do zatvorenia spojenia, RFC 9112 §6.3 a §7.1). S [`VolbyRozsahu::bez_dlzky`] sa telo použije ako prúd od bajtu 0
//!   s **neznámou dĺžkou**: [`ZdrojBajtov::dlzka`] je [`NEZNAMA_DLZKA`], kým prúd neskončí (koniec tela = koniec
//!   súboru, odvtedy je dĺžka známa). Čítanie od polohy odvodenej od neznámej dĺžky (čítačka hľadá koniec súboru –
//!   trvanie MPEG-TS z konca) na server nejde ([`NEZNAMA_DLZKA_CHYBA`]). Prvý skok skúsi `Range` od tej pozície ako
//!   pri H381 (jediná požiadavka navyše; 206 s `Content-Range` dá aj celkovú dĺžku, RFC 9110 §14.4) – inak len
//!   postupne. Kým dĺžka nie je známa, prehrávač pretáčanie vopred odmietne ([`Ovladanie::bez_pretacania`]).

use std::io::{ErrorKind, Read};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::zdroj::ZdrojBajtov;
use orchidea_siet::http;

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
    /// **H395:** telo po kúskoch (`Transfer-Encoding: chunked`, RFC 9112 §7.1) – pre denník
    pub po_kuskoch: bool,
    /// **H406:** prvé slovo poľa `Content-Type` (RFC 9110 §8.3, bez parametrov), očistené na krátke slovo
    /// (`video/mp2t`, `application/vnd.apple.mpegurl`, `text/html`) – pre denník; iný text servera `None`
    pub typ_obsahu: Option<String>,
    /// **H406:** odpoveď prišla po presmerovaní (Xtream → server s filmom) – pre denník (adresa nikdy)
    pub presmerovane: bool,
    pub telo: Box<dyn Read + Send>,
}

impl std::fmt::Debug for OdpovedRozsahu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "OdpovedRozsahu({}, {:?}, telo {:?} B, po kúskoch {})",
            self.stav, self.rozsah, self.dlzka_tela, self.po_kuskoch
        )
    }
}

/// **H395:** polia denníka o odpovedi, z ktorej sa zdroj neotvoril (bez adresy) – ako [`Ovladanie::opis_zdroja`].
pub fn opis_odpovede(o: &OdpovedRozsahu) -> String {
    let dlzka =
        if o.stav == 206 { o.rozsah.and_then(|r| r.celkom).is_some() } else { o.dlzka_tela.is_some() };
    opis(
        &PrvaOdpoved {
            stav: o.stav,
            prijima: o.prijima_rozsahy.clone(),
            dlzka,
            kusky: o.po_kuskoch,
            typ: o.typ_obsahu.clone(),
            presmerovane: o.presmerovane,
        },
        "-",
    )
}

/// **H406:** polia denníka navyše o prvej odpovedi – `typ=<prvé slovo Content-Type|-> presmerovane=<ano|nie>` (bez
/// adresy). Idú na koniec riadka `FILM_ZDROJ` (za `kontajner=`), aby sa doterajší tvar riadka nezmenil.
pub fn polia_odpovede(typ: Option<&str>, presmerovane: bool) -> String {
    format!("typ={} presmerovane={}", typ.unwrap_or("-"), ano_nie(presmerovane))
}

/// H381/H395: čo povedala prvá odpoveď servera (pre denník).
#[derive(Debug, Clone)]
struct PrvaOdpoved {
    stav: u16,
    /// pole `Accept-Ranges`
    prijima: Option<String>,
    /// dĺžka súboru (200: `Content-Length`, 206: celková v `Content-Range`)
    dlzka: bool,
    /// telo po kúskoch (`Transfer-Encoding: chunked`)
    kusky: bool,
    /// H406: prvé slovo `Content-Type` a či prišla po presmerovaní
    typ: Option<String>,
    presmerovane: bool,
}

fn ano_nie(b: bool) -> &'static str {
    if b { "ano" } else { "nie" }
}

fn opis(p: &PrvaOdpoved, range: &str) -> String {
    format!(
        "prva_odpoved={} dlzka={} chunked={} accept_ranges={} range={range}",
        p.stav,
        ano_nie(p.dlzka),
        ano_nie(p.kusky),
        p.prijima.as_deref().unwrap_or("-")
    )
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

/// **H395:** [`ZdrojBajtov::dlzka`] zdroja, ktorého dĺžku server neposlal (200 bez `Content-Length`), kým prúd
/// neskončí – čítačky kontajnerov s ním počítajú ako s veľmi dlhým súborom; koniec prúdu dá kratšie čítanie (0 B).
pub const NEZNAMA_DLZKA: u64 = 1 << 62;

/// H395: od tejto polohy je pri neznámej dĺžke poloha odvodená od [`NEZNAMA_DLZKA`] (čítačka hľadá koniec súboru) –
/// požiadavka na server nejde.
const HRANICA_NEZNAMEJ: u64 = NEZNAMA_DLZKA / 2;

/// **H395:** chyba čítania „od konca“ pri neznámej dĺžke (trvanie MPEG-TS z konca súboru a pod.) – bez siete.
pub const NEZNAMA_DLZKA_CHYBA: &str = "dĺžka súboru neznáma (server ju neposlal)";

/// **H395:** súbor s indexom na konci (MP4 s `moov` za údajmi) zo servera bez dĺžky a bez `Range` – text pre denník.
pub const BEZ_DLZKY_A_PRETACANIA: &str =
    "server neposiela dĺžku ani pretáčanie – tento súbor sa nedá prehrať bez stiahnutia celého";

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
    /// **H395:** zdroj bez `Range` – po **prerušenom spojení** (výpadok siete, server zavrel spojenie počas pauzy) sa
    /// smie znova čítať od 0 a preskočiť najviac toľko bajtov, aby film pokračoval tam, kde bol (bez toho by skončil
    /// a od miesta by sa už nedalo pokračovať – pretáčanie nejde); skok z prehrávača ostáva na `preskocit_najviac`
    pub obnova_najviac: u64,
    /// **H395:** prvá odpoveď bez dĺžky súboru (200 bez `Content-Length`, 206 s `Content-Range: …/*`) otvorí zdroj
    /// s neznámou dĺžkou ([`NEZNAMA_DLZKA`]) – film hrá postupným čítaním; `false` = [`Otvorenie::BezRozsahu`] ako
    /// predtým (volajúci rozhodne – živý prúd, titulky)
    pub bez_dlzky: bool,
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
            // ≈ 2 h filmu pri 8 Mb/s; dobehnutie miesta beží počas prehrávania toho, čo je vo fronte
            obnova_najviac: 8 << 30,
            bez_dlzky: false,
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
    /// H381: stav prvej odpovede, pole `Accept-Ranges`, H395: dĺžka a kúsky (pre denník)
    prva: OnceLock<PrvaOdpoved>,
    /// **H395:** dĺžka súboru; [`NEZNAMA_DLZKA`] = server ju neposlal a prúd ešte neskončil
    dlzka: AtomicU64,
}

impl Spolocne {
    fn otvarac(&self) -> MutexGuard<'_, Arc<dyn Otvarac>> {
        self.otvarac.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn dlzka(&self) -> u64 {
        self.dlzka.load(Ordering::Acquire)
    }

    fn dlzka_znama(&self) -> bool {
        self.dlzka() != NEZNAMA_DLZKA
    }

    /// H395: prvá odpoveď dĺžku nemala (server posiela celý súbor bez nej – aj keď ju neskôr dal `Content-Range`).
    fn prva_bez_dlzky(&self) -> bool {
        self.prva.get().is_some_and(|p| !p.dlzka)
    }

    /// H395: dĺžka zistená (koniec prúdu, `Content-Range`) – len raz, potom sa nemení.
    fn nastav_dlzku(&self, d: u64) {
        let _ = self.dlzka.compare_exchange(
            NEZNAMA_DLZKA,
            d.min(NEZNAMA_DLZKA - 1),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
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

    /// **H381:** zdroj nedovoľuje pretáčanie (server `Range` nevie) – prehrávač posun vopred odmietne. **H395:** ani
    /// kým dĺžka súboru nie je známa (server ju neposlal) – posun kontajnera by hľadal v neznámom rozsahu; ani zo
    /// servera bez dĺžky, ktorého `Range` sa ešte neoveril (prúd sa prečítal po koniec bez skoku – prvý posun by mohol
    /// skončiť chybou a s ňou film).
    pub fn bez_pretacania(&self) -> bool {
        let c = self.0.citanie();
        c == CitanieOdPozicie::Nie
            || !self.0.dlzka_znama()
            || (self.0.prva_bez_dlzky() && c == CitanieOdPozicie::Nezname)
    }

    /// **H395:** dĺžka súboru je známa (prvá odpoveď ju mala, alebo ju dal neskôr `Content-Range` či koniec prúdu).
    pub fn dlzka_znama(&self) -> bool {
        self.0.dlzka_znama()
    }

    /// **H381:** polia denníka o zdroji – `prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=neoverene`
    /// (bez adresy; H395: dĺžka a kúsky z prvej odpovede).
    pub fn opis_zdroja(&self) -> String {
        let p = self.0.prva.get().cloned().unwrap_or(PrvaOdpoved {
            stav: 0,
            prijima: None,
            dlzka: false,
            kusky: false,
            typ: None,
            presmerovane: false,
        });
        opis(&p, self.0.citanie().slovo())
    }

    /// **H406:** [`polia_odpovede`] prvej odpovede zdroja (`typ=… presmerovane=…`).
    pub fn polia_prvej_odpovede(&self) -> String {
        match self.0.prva.get() {
            Some(p) => polia_odpovede(p.typ.as_deref(), p.presmerovane),
            None => polia_odpovede(None, false),
        }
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
    /// **H395:** poloha, kde sa spojenie prerušilo – obnova zdroja bez `Range` smie preskočiť až
    /// [`VolbyRozsahu::obnova_najviac`]
    prerusene: Option<u64>,
    /// H395: koľko obnov s veľkým preskočením už bolo
    obnov: u32,
}

/// **H395:** najviac obnov s preskočením nad [`VolbyRozsahu::preskocit_najviac`] za film.
const OBNOV_NAJVIAC: u32 = 3;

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

/// Súbor na serveri s čítaním od pozície (H395: dĺžka v [`Spolocne::dlzka`] – môže byť neznáma).
pub struct ZdrojRozsahu {
    znacka: Option<String>,
    volby: VolbyRozsahu,
    sp: Arc<Spolocne>,
    stav: Mutex<Stav>,
}

impl std::fmt::Debug for ZdrojRozsahu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.sp.dlzka_znama() {
            true => write!(f, "ZdrojRozsahu({} B, značka {})", self.sp.dlzka(), self.znacka.is_some()),
            false => write!(f, "ZdrojRozsahu(dĺžka neznáma, značka {})", self.znacka.is_some()),
        }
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
            dlzka: AtomicU64::new(NEZNAMA_DLZKA),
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
        let dlzka_prvej =
            if o.stav == 206 { o.rozsah.and_then(|r| r.celkom).is_some() } else { o.dlzka_tela.is_some() };
        let _ = sp.prva.set(PrvaOdpoved {
            stav: o.stav,
            prijima: o.prijima_rozsahy.clone(),
            dlzka: dlzka_prvej,
            kusky: o.po_kuskoch,
            typ: o.typ_obsahu.clone(),
            presmerovane: o.presmerovane,
        });
        // H395: dĺžka `None` = neznáma (ostáva [`NEZNAMA_DLZKA`], kým prúd neskončí)
        let zdroj = |dlzka: Option<u64>, koniec: u64, o: OdpovedRozsahu, sp: Arc<Spolocne>| {
            if let Some(d) = dlzka {
                sp.nastav_dlzku(d);
            }
            ZdrojRozsahu {
                znacka: o.znacka.clone(),
                volby,
                sp,
                stav: Mutex::new(Stav {
                    bloky: Vec::new(),
                    prud: Some(Prud { od: 0, poz: 0, koniec, usek: false, telo: o.telo }),
                    dalej: None,
                    prerusene: None,
                    obnov: 0,
                }),
            }
        };
        match o.stav {
            206 => {
                let r = o
                    .rozsah
                    .ok_or_else(|| Chyba::PoskodeneData("sieť: odpoveď 206 bez Content-Range".into()))?;
                if r.celkom.is_none() && !volby.bez_dlzky {
                    return Ok(Otvorenie::BezRozsahu(o));
                }
                if r.od != 0 {
                    return Err(Chyba::PoskodeneData(format!(
                        "sieť: server vrátil rozsah od {} namiesto od 0",
                        r.od
                    )));
                }
                // H395: `Content-Range: bytes 0-…/*` – rozsahy fungujú, celková dĺžka neznáma
                Ok(Otvorenie::Rozsah(zdroj(r.celkom, r.po.saturating_add(1), o, sp)))
            }
            // **H381:** celý súbor so známou dĺžkou – telo je prúd od bajtu 0 (žiadne spojenie navyše); či server
            // vie `Range`, ukáže prvý skok ([`CitanieOdPozicie::Nezname`])
            200 => match o.dlzka_tela {
                Some(0) => Err(Chyba::Chybajuce("sieť: súbor na serveri je prázdny".into())),
                Some(dlzka) => {
                    sp.nastav_citanie(CitanieOdPozicie::Nezname);
                    Ok(Otvorenie::Rozsah(zdroj(Some(dlzka), dlzka, o, sp)))
                }
                // **H395:** celý súbor bez dĺžky (po kúskoch alebo do zatvorenia spojenia) – prúd od bajtu 0 s neznámou
                // dĺžkou; koniec tela = koniec súboru
                None if volby.bez_dlzky => {
                    sp.nastav_citanie(CitanieOdPozicie::Nezname);
                    Ok(Otvorenie::Rozsah(zdroj(None, NEZNAMA_DLZKA, o, sp)))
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
        // H395: pri neznámej dĺžke vždy celý zvyšok `bytes=od-` (koniec úseku by mohol byť za koncom súboru)
        let znama = self.sp.dlzka_znama();
        let mut po = if usek == 0 || !znama || self.sp.bez_usekov.load(Ordering::Relaxed) {
            None
        } else {
            Some(od.saturating_add(usek - 1).min(self.sp.dlzka() - 1))
        };
        loop {
            let dlzka = self.sp.dlzka();
            let znama = self.sp.dlzka_znama();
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
                    let ina_dlzka = znama && r.celkom.is_some_and(|c| c != dlzka);
                    let ina_znacka = matches!((&self.znacka, &o.znacka), (Some(a), Some(b)) if a != b);
                    if ina_dlzka || ina_znacka {
                        return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
                    }
                    // **H395:** dĺžka bola neznáma – celková dĺžka z `Content-Range` (RFC 9110 §14.4); odteraz sa
                    // smie pretáčať ako pri H381
                    let dlzka = match r.celkom {
                        Some(c) if !znama => {
                            self.sp.nastav_dlzku(c);
                            c
                        }
                        _ => dlzka,
                    };
                    let koniec = r.po.saturating_add(1).min(dlzka);
                    // H381: prvá odpoveď bola 200 – server vie `Range` len od nenulovej pozície
                    if self.sp.citanie() == CitanieOdPozicie::Nezname {
                        self.sp.nastav_citanie(CitanieOdPozicie::LenOdNenulovej);
                    }
                    return Ok(Prud { od, poz: od, koniec, usek: koniec < dlzka, telo: o.telo });
                }
                // **H381:** od bajtu 0 je celý súbor (200) to isté ako rozsah od 0 – server, ktorý na `bytes=0-…`
                // posiela 200 a od nenulovej pozície 206 (rovnaká dĺžka a značka = ten istý súbor); H395: pri neznámej
                // dĺžke telo bez nej (koniec tela = koniec súboru)
                Ok(o)
                    if o.stav == 200
                        && od == 0
                        && (if znama {
                            o.dlzka_tela == Some(dlzka)
                                || (o.dlzka_tela.is_none() && self.sp.prva_bez_dlzky())
                        } else {
                            o.dlzka_tela != Some(0)
                        })
                        && (self.znacka.is_none() || o.znacka == self.znacka) =>
                {
                    return Ok(Prud { od: 0, poz: 0, koniec: dlzka, usek: false, telo: o.telo });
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
                    if znama && o.dlzka_tela.is_some_and(|d| d != dlzka) {
                        return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
                    }
                    self.sp.nastav_citanie(CitanieOdPozicie::Nie);
                    return Ok(Prud { od: 0, poz: 0, koniec: dlzka, usek: false, telo: o.telo });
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
        // H395: obnova po prerušenom spojení – dobehnúť miesto, kde film je (skok prehrávača nie)
        // (najviac [`OBNOV_NAJVIAC`]-krát za film – server, ktorý spojenie preruší vždy na tom istom mieste, nečíta
        // film dookola)
        let obnova = s.prerusene == Some(poz) && s.obnov < OBNOV_NAJVIAC;
        let najviac = if obnova {
            self.volby.obnova_najviac.max(self.volby.preskocit_najviac)
        } else {
            self.volby.preskocit_najviac
        };
        let dopredu =
            s.prud.as_ref().is_some_and(|p| p.poz <= poz && poz < p.koniec && poz - p.poz <= najviac);
        if !dopredu {
            if poz > najviac {
                return Err(Chyba::Chybajuce(format!("sieť: {NEDOVOLUJE_PRETACANIE}")));
            }
            s.prud = None;
            if obnova && poz > self.volby.preskocit_najviac {
                s.obnov += 1;
            }
            self.sp.poziadaviek.fetch_add(1, Ordering::Relaxed);
            let otvarac = self.sp.otvarac().clone();
            let o = otvarac.otvor(0, None)?;
            let (dlzka, znama) = (self.sp.dlzka(), self.sp.dlzka_znama());
            let od = match (o.stav, o.rozsah) {
                (200, _) => 0,
                (206, Some(r)) if r.celkom.is_none_or(|c| !znama || c == dlzka) => r.od,
                (stav, _) if odmietnuta(stav) => {
                    return Err(Chyba::VstupVystup(format!("sieť: server adresu odmietol ({stav})")));
                }
                (stav, _) => return Err(chyba_stavu(stav)),
            };
            if znama && o.stav == 200 && o.dlzka_tela.is_some_and(|d| d != dlzka) {
                return Err(Chyba::PoskodeneData("sieť: súbor sa na serveri zmenil".into()));
            }
            if od > poz {
                return Err(Chyba::PoskodeneData(format!(
                    "sieť: server vrátil rozsah od {od} namiesto od 0"
                )));
            }
            s.prud = Some(Prud { od, poz: od, koniec: dlzka, usek: false, telo: o.telo });
        }
        let Some(p) = s.prud.as_mut() else { return Ok(()) };
        let n = poz - p.poz;
        // po kúskoch – Stop prehrávača (vlákno „lyra-prud“) preskakovanie preruší hneď
        let mut k = 0u64;
        let mut chyba = None;
        while k < n {
            if crate::vlakno::zastavene() {
                chyba = Some(Chyba::VstupVystup("sieť: prehrávanie zastavené".into()));
                break;
            }
            match std::io::copy(&mut (&mut p.telo).take((n - k).min(8 << 20)), &mut std::io::sink()) {
                Ok(0) => break,
                Ok(m) => k += m,
                // H395: TLS bez close_notify pri neznámej dĺžke = koniec prúdu (vetva nižšie)
                Err(e) if !self.sp.dlzka_znama() && http::je_telo_bez_close_notify(&e) => break,
                Err(e) => {
                    chyba = Some(Chyba::VstupVystup(format!("sieť: {e}")));
                    break;
                }
            }
        }
        p.poz += k;
        self.sp.bajtov.fetch_add(k, Ordering::Relaxed);
        if let Some(e) = chyba {
            s.prud = None;
            return Err(e);
        }
        if k == n && s.prerusene.is_some_and(|x| x <= poz) {
            s.prerusene = None;
        }
        if k < n {
            let koniec = p.poz;
            s.prud = None;
            // **H395:** telo bez dĺžky skončilo pred cieľom skoku – koniec súboru je tu (predčasný koniec tela po
            // kúskoch je chyba čítania vyššie); čítanie za ním dá 0 B
            if !self.sp.dlzka_znama() {
                self.sp.nastav_dlzku(koniec);
                return Ok(());
            }
            return Err(Chyba::VstupVystup(format!("sieť: spojenie skončilo pri bajte {koniec}")));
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
        // **H395:** poloha odvodená od neznámej dĺžky (čítačka hľadá koniec súboru) – na server nejde
        if !self.sp.dlzka_znama() && zaciatok >= HRANICA_NEZNAMEJ {
            return Err(Chyba::Chybajuce(format!("sieť: {NEZNAMA_DLZKA_CHYBA}")));
        }
        let n = self.volby.blok.min(self.sp.dlzka().saturating_sub(zaciatok)) as usize;
        let mut d = vec![0u8; n];
        let mut hotovo = 0;
        let mut zlyhani = 0u32;
        while hotovo < n {
            let poz = zaciatok + hotovo as u64;
            // H395: prúd neznámej dĺžky medzitým skončil – blok je posledný a kratší
            if poz >= self.sp.dlzka() {
                break;
            }
            let mimo = |s: &Stav| s.prud.as_ref().is_none_or(|p| p.poz != poz || p.poz >= p.koniec);
            // H381: server `Range` nevie – preskočenie tým istým spojením alebo nové od 0 (chyba = prúd ostáva)
            if mimo(s) && self.sp.citanie() == CitanieOdPozicie::Nie {
                match self.postupne(s, poz) {
                    Ok(()) => {}
                    Err(e) if e.to_string().contains(NEDOVOLUJE_PRETACANIE) || crate::vlakno::zastavene() => {
                        return Err(e);
                    }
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
                let (usek, pokracuje) = match (s.prud.take(), s.dalej) {
                    (Some(p), _) if p.poz == poz => {
                        let u = p.koniec - p.od;
                        p.dokonci();
                        (u, true)
                    }
                    (Some(p), _) => {
                        p.opusti();
                        (0, false)
                    }
                    (None, Some((kde, u))) if kde == poz => (u, true),
                    (None, _) => (0, false),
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
                match self.ziadaj(poz, usek) {
                    Ok(p) => s.prud = Some(p),
                    // H395: pokračovanie za dočítaným úsekom neznámej dĺžky (`Content-Range: …/*`) a 416 – koniec
                    // súboru je tu
                    Err(Chyba::MimoRozsahu(_)) if pokracuje && !self.sp.dlzka_znama() => {
                        self.sp.nastav_dlzku(poz);
                        break;
                    }
                    Err(e) => return Err(e),
                }
                // H381: server práve ukázal, že `Range` nevie – telo je od 0, na `poz` sa preskočí (vetva vyššie)
                if mimo(s) {
                    continue;
                }
            }
            let Some(p) = s.prud.as_mut() else { continue };
            let k = (n - hotovo).min(usize::try_from(p.koniec - p.poz).unwrap_or(usize::MAX));
            let bez_konca = p.koniec == NEZNAMA_DLZKA;
            let chyba = match p.telo.read(&mut d[hotovo..hotovo + k]) {
                // **H395:** telo bez dĺžky skončilo – koniec súboru (RFC 9112 §6.3: po kúskoch posledný kúsok 0, inak
                // zatvorenie spojenia); predčasný koniec kúskov je chyba čítania (vetva nižšie, obnova)
                Ok(0) if bez_konca && !self.sp.dlzka_znama() => {
                    s.prud = None;
                    self.sp.nastav_dlzku(poz);
                    break;
                }
                // H395: telo do zatvorenia spojenia cez TLS bez close_notify (RFC 8446 §6.1, H126) – pri filme neznámej
                // dĺžky koniec súboru (inak by obnova čítala celý film znova, aby našla ten istý koniec)
                Err(e) if bez_konca && !self.sp.dlzka_znama() && http::je_telo_bez_close_notify(&e) => {
                    s.prud = None;
                    self.sp.nastav_dlzku(poz);
                    break;
                }
                Ok(0) => Chyba::VstupVystup(format!("sieť: spojenie skončilo pri bajte {poz}")),
                Ok(k) => {
                    hotovo += k;
                    p.poz += k as u64;
                    self.sp.bajtov.fetch_add(k as u64, Ordering::Relaxed);
                    zlyhani = 0;
                    // H169: úsek dočítaný – spojenie späť do bazéna hneď (nie až pri ďalšej požiadavke)
                    if p.poz >= p.koniec
                        && p.koniec < self.sp.dlzka()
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
            // spojenie sa prerušilo – pokračuje sa od posledného prijatého bajtu novou požiadavkou (H395: zdroj bez
            // `Range` od 0 a preskočením až po toto miesto)
            s.prud = None;
            s.prerusene = Some(poz);
            zlyhani += 1;
            if zlyhani >= self.volby.pokusov {
                return Err(chyba);
            }
            self.sp.opakovani.fetch_add(1, Ordering::Relaxed);
            orchidea_siet::odolnost::zapocitaj_opakovanie(); // H52
            std::thread::sleep(self.volby.prestavka * (1 << (zlyhani - 1).min(4)));
        }
        // H395: posledný blok prúdu neznámej dĺžky je kratší
        d.truncate(hotovo);
        let d: Arc<[u8]> = d.into();
        if d.is_empty() {
            return Ok(d);
        }
        if s.bloky.len() >= self.volby.blokov {
            s.bloky.remove(0);
        }
        s.bloky.push((zaciatok, d.clone()));
        Ok(d)
    }
}

impl ZdrojBajtov for ZdrojRozsahu {
    /// H395: [`NEZNAMA_DLZKA`], kým server dĺžku nepovedal a prúd neskončil.
    fn dlzka(&self) -> u64 {
        self.sp.dlzka()
    }

    fn citaj_na(&self, pozicia: u64, ciel: &mut [u8]) -> Vysledok<usize> {
        if pozicia >= self.sp.dlzka() || ciel.is_empty() {
            return Ok(0);
        }
        let mut s = self.stav.lock().unwrap_or_else(|e| e.into_inner());
        let mut hotovo = 0;
        while hotovo < ciel.len() && pozicia + (hotovo as u64) < self.sp.dlzka() {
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
                po_kuskoch: false,
                typ_obsahu: None,
                presmerovane: false,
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
                po_kuskoch: false,
                typ_obsahu: None,
                presmerovane: false,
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
                    po_kuskoch: false,
                    typ_obsahu: None,
                    presmerovane: false,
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
                    po_kuskoch: false,
                    typ_obsahu: None,
                    presmerovane: false,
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

    /// **H395:** skúšobný server bez dĺžky a bez `Range` (vždy 200 bez `Content-Length`, telo po kúskoch); prvé telo
    /// sa voliteľne preruší po `prerusit` bajtoch (chyba čítania – predčasný koniec kúskov).
    struct BezDlzkyBezRange {
        data: Vec<u8>,
        prerusit: AtomicUsize,
        poziadavky: Mutex<Vec<u64>>,
    }

    impl Otvarac for BezDlzkyBezRange {
        fn otvor(&self, od: u64, _: Option<&str>) -> Vysledok<OdpovedRozsahu> {
            self.poziadavky.lock().unwrap().push(od);
            let po = self.prerusit.swap(0, Ordering::AcqRel);
            Ok(OdpovedRozsahu {
                stav: 200,
                rozsah: None,
                dlzka_tela: None,
                znacka: None,
                prijima_rozsahy: None,
                po_kuskoch: true,
                typ_obsahu: None,
                presmerovane: false,
                telo: Box::new(Prerusene {
                    data: std::io::Cursor::new(self.data.clone()),
                    zostava: if po == 0 { usize::MAX } else { po },
                }),
            })
        }
    }

    fn bez_dlzky(d: &[u8], prerusit: usize, preskocit: u64) -> (Arc<BezDlzkyBezRange>, ZdrojRozsahu) {
        let o = Arc::new(BezDlzkyBezRange {
            data: d.to_vec(),
            prerusit: AtomicUsize::new(prerusit),
            poziadavky: Mutex::new(Vec::new()),
        });
        let v = VolbyRozsahu { bez_dlzky: true, preskocit_najviac: preskocit, ..rychle() };
        match ZdrojRozsahu::otvor(o.clone(), v).unwrap() {
            Otvorenie::Rozsah(z) => (o, z),
            Otvorenie::BezRozsahu(o) => panic!("s bez_dlzky čakal sa zdroj, prišlo {o:?}"),
        }
    }

    /// **H395 [F] (IPTV 23. 12.: `priamy prúd bez dĺžky súboru a bez čítania od pozície (stav 200, accept_ranges=-)`):**
    /// s [`VolbyRozsahu::bez_dlzky`] zdroj neznámej dĺžky – postupné čítanie, čítanie „od konca“ bez požiadavky, prvý skok
    /// jedna požiadavka s `Range` (server ho nevie → len postupne), skok dopredu tým istým spojením, koniec prúdu = dĺžka.
    #[test]
    fn h395_bez_dlzky_len_postupne() {
        let d = data(100_000);
        let (o, z) = bez_dlzky(&d, 0, 50_000);
        let ovl = z.ovladanie();
        let pz = || o.poziadavky.lock().unwrap().len();
        assert_eq!(z.dlzka(), NEZNAMA_DLZKA);
        assert!(ovl.bez_pretacania() && !ovl.dlzka_znama());
        let opis = ovl.opis_zdroja();
        assert_eq!(opis, "prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=neoverene");
        let mut b = vec![0u8; 3000];
        z.citaj_presne(0, &mut b).unwrap();
        assert_eq!(b[..], d[..3000]);
        // čítačka hľadá koniec súboru (trvanie MPEG-TS z konca) – chyba bez požiadavky, prúd ostal
        let e = z.citaj_na(NEZNAMA_DLZKA - 100_000, &mut b).unwrap_err();
        assert!(e.to_string().contains(NEZNAMA_DLZKA_CHYBA), "{e}");
        assert_eq!(pz(), 1);
        z.citaj_presne(3000, &mut b).unwrap();
        assert_eq!(b[..], d[3000..6000]);
        assert_eq!(pz(), 1, "súvislé čítanie tým istým telom");
        // prvý skok: jedna požiadavka s Range (200 → len postupne), telo od 0 sa preskočí
        z.citaj_presne(40_000, &mut b).unwrap();
        assert_eq!(b[..], d[40_000..43_000]);
        assert_eq!((pz(), ovl.citanie_od_pozicie()), (2, CitanieOdPozicie::Nie));
        // dopredu tým istým spojením
        z.citaj_presne(80_000, &mut b).unwrap();
        assert_eq!(b[..], d[80_000..83_000]);
        assert_eq!(pz(), 2);
        // do konca prúdu: kratšie čítanie, dĺžka známa, za koncom 0 B
        let mut v = vec![0u8; 50_000];
        assert_eq!(z.citaj_na(83_000, &mut v).unwrap(), 17_000);
        assert!(v[..17_000] == d[83_000..]);
        assert!(ovl.dlzka_znama());
        assert_eq!(z.dlzka(), 100_000);
        assert_eq!(z.citaj_na(100_000, &mut b).unwrap(), 0);
        assert!(ovl.bez_pretacania(), "server Range nevie");
        // späť v limite: nové spojenie od 0
        z.citaj_presne(30_000, &mut b).unwrap();
        assert_eq!(b[..], d[30_000..33_000]);
        assert_eq!(pz(), 3);
        assert!(o.poziadavky.lock().unwrap().iter().all(|&od| od < 100_000), "{:?}", o.poziadavky);
    }

    /// **H395:** skok za koniec prúdu neznámej dĺžky (odkaz SeekHead za koncom) v limite preskočenia – dĺžka sa zistí,
    /// čítanie vráti 0 B (nie chybu „spojenie skončilo“); prerušené telo po kúskoch sa obnoví (od 0 a preskočenie).
    #[test]
    fn h395_bez_dlzky_koniec_pri_skoku_a_prerusenie() {
        let d = data(60_000);
        let (_, z) = bez_dlzky(&d, 0, 200_000);
        let mut b = vec![0u8; 1000];
        z.citaj_presne(0, &mut b).unwrap();
        assert_eq!(z.citaj_na(150_000, &mut b).unwrap(), 0);
        assert_eq!(z.dlzka(), 60_000);
        z.citaj_presne(59_000, &mut b).unwrap();
        assert_eq!(b[..], d[59_000..]);
        // prvé telo sa preruší po 10 000 B: obnova novým spojením od 0 a preskočením, údaje sedia
        let (o, z) = bez_dlzky(&d, 10_000, 200_000);
        let mut v = vec![0u8; 60_000];
        z.citaj_presne(0, &mut v).unwrap();
        assert!(v == d);
        assert!(z.ovladanie().statistika().opakovani >= 1);
        assert!(o.poziadavky.lock().unwrap().len() >= 2);
        assert_eq!(z.citaj_na(60_000, &mut v).unwrap(), 0);
    }

    /// **H395:** zdroj bez `Range` a prerušené spojenie ďalej, ako dovolí skok (`preskocit_najviac`) – obnova novým
    /// spojením od 0 dobehne miesto ([`VolbyRozsahu::obnova_najviac`]; výpadok siete, server zavrel spojenie počas pauzy),
    /// film pokračuje; skok prehrávača rovnako ďaleko ostáva jasná chyba.
    #[test]
    fn h395_obnova_po_preruseni_dobehne_miesto() {
        let d = data(100_000);
        let (o, z) = bez_dlzky(&d, 40_000, 10_000);
        let mut v = vec![0u8; 60_000];
        z.citaj_presne(0, &mut v).unwrap();
        assert!(v[..] == d[..60_000]);
        let ovl = z.ovladanie();
        assert_eq!(ovl.citanie_od_pozicie(), CitanieOdPozicie::Nie);
        assert!(ovl.statistika().opakovani >= 1);
        assert_eq!(o.poziadavky.lock().unwrap().len(), 2, "obnova jedným spojením od 0");
        // skok prehrávača o 30 000 (viac ako 10 000) – chyba, čítanie pokračuje tam, kde bolo
        let mut b = vec![0u8; 1000];
        let e = z.citaj_presne(91_000, &mut b).unwrap_err();
        assert!(e.to_string().contains(NEDOVOLUJE_PRETACANIE), "{e}");
        let mut v = vec![0u8; 40_000];
        z.citaj_presne(60_000, &mut v).unwrap();
        assert!(v[..] == d[60_000..]);
        // to isté so známou dĺžkou (H381: 200 s Content-Length, server bez Range)
        let s = PametovyServer::novy(d.clone(), None);
        s.bez_rozsahu.store(true, Ordering::Release);
        s.prerusit_po.store(40_000, Ordering::Release);
        let z = zdroj(&s, VolbyRozsahu { preskocit_najviac: 10_000, ..rychle() });
        s.prerusit_po.store(0, Ordering::Release);
        let mut v = vec![0u8; 100_000];
        z.citaj_presne(0, &mut v).unwrap();
        assert!(v == d);
    }

    /// **H395:** bez [`VolbyRozsahu::bez_dlzky`] ostáva odpoveď bez dĺžky [`Otvorenie::BezRozsahu`] (titulky H223, lyra-mpv
    /// živý prúd) a [`opis_odpovede`] dá riadok denníka aj bez zdroja.
    #[test]
    fn h395_bez_volby_bez_rozsahu_a_opis() {
        let o = Arc::new(BezDlzkyBezRange {
            data: data(1000),
            prerusit: AtomicUsize::new(0),
            poziadavky: Mutex::new(Vec::new()),
        });
        match ZdrojRozsahu::otvor(o, rychle()).unwrap() {
            Otvorenie::BezRozsahu(o) => {
                assert_eq!(
                    opis_odpovede(&o),
                    "prva_odpoved=200 dlzka=nie chunked=ano accept_ranges=- range=-"
                )
            }
            Otvorenie::Rozsah(_) => panic!("bez voľby bez_dlzky"),
        }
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
