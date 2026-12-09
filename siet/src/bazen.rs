//! **Bazén trvalých spojení HTTP/1.1 (H54)** – jedno spojenie TCP (a jedna výmena TLS) pre veľa požiadaviek.
//!
//! Príčina (vlastník, 7. 12. 2026): „veľmi pomaly načítava plagáty“ (S3, IPTV VOD, Doplnky) a IPTV má byť plynulé.
//! \[F\] Pred H54 klient vždy poslal `Connection: close` – každý plagát, každý segment HLS a každá požiadavka S3 =
//! nové spojenie TCP, pri `https://` aj nová výmena TLS (na Cortex-A53 desiatky až stovky ms).
//!
//! Podľa **RFC 9112** 9.3 (HTTP/1.1 je predvolene trvalé; voľba `close` v poli `Connection` – RFC 9110 7.6.1 – ho
//! končí; HTTP/1.0 len s `keep-alive`; spojenie ostane len vtedy, keď má každá správa vlastnú dĺžku – 6.3), 9.3.1
//! a **RFC 9110** 9.2.2 (automaticky sa opakuje len idempotentná požiadavka a len raz), 9.6 (zatvorenie). Pole
//! `Keep-Alive: timeout=` (RFC 2068 19.7.1.1, de facto) čas nečinnosti skráti.
//!
//! - **Kľúč** ([`Kluc`]): schéma, hostiteľ, port a pri TLS meno servera (SNI – to isté meno overil certifikát).
//!   Všetky overovače v ORCHIDEI sú zoznam autorít Mozilla; `https://` bez overovača sa ani z bazéna nepošle.
//! - **Limity:** najviac [`NA_HOSTITELA`] nečinných spojení na kľúč a [`SPOLU`] spolu – nad limit sa zavrie
//!   najstaršie. Aktívne spojenia (práve čítané telo) bazén neobmedzuje.
//! - **Nečinné spojenie sa zahodí** po [`NECINNOST`] (skôr podľa `Keep-Alive: timeout=` mínus [`REZERVA`]), po
//!   `Connection: close` od servera, po chybe a **vždy, keď telo odpovede nebolo prečítané celé** (dlhý prúd,
//!   film po rozsahoch, preskočený zvyšok) – zvyšok tela by sa inak prečítal ako začiatok ďalšej odpovede.
//! - **Chladne:** žiadne vlákno ani časovač – staré spojenia sa upracú pri ďalšom použití bazéna.
//! - **Skúška živosti:** pred použitím sa nečinné spojenie pozrie bez čakania (`peek` neblokujúco): koniec (server
//!   ho zavrel), nevyžiadané dáta (odpoveď 408, upozornenie TLS close_notify) alebo chyba → zahodí sa.
//! - **Opakovanie:** GET a HEAD, ktoré na **znovu použitom** spojení zlyhajú pred prvým bajtom odpovede (server ho
//!   medzitým zavrel – koniec, RST; **H117:** aj „sieť/hostiteľ nedostupný“ – stará cesta spojenia po nečinnosti
//!   neplatí), sa **raz** pošlú na novom spojení (RFC 9112 9.3.1) a ostatné nečinné spojenia toho istého kľúča sa
//!   zahodia (rovnako staré – denník 02 X96 8. 12.: `S3: detail – chyba (sieť nedostupná)` a o 4 s všetko v poriadku;
//!   [`posledne_zlyhanie`] dá volajúcemu do záznamu, či zlyhalo znovu použité spojenie). **H117:** rovnako PUT –
//!   idempotentný aj s telom (RFC 9110 9.2.2: S3 hlásenie priebehu každých 10 s, nastavenia, služba sledovania);
//!   predtým išiel vždy na nové spojenie (TCP a výmena TLS každých 10 s počas filmu). Iné metódy (POST, PATCH,
//!   DELETE) nečinné spojenie **neberú** – idú vždy na nové, aby údaj „odoslané“ ([`Zlyhanie::odoslane`]) ostal
//!   pravdivý (S3: jednorazový obnovovací token) –, po úplnej odpovedi ho však do bazéna vrátia.
//! - **Počítadlá** ([`StavBazena`]): nové spojenia, znovu použité, zahodené – len čísla, nikdy adresy ani mená.
//!   Spoločný bazén procesu ([`spolocny`]) ich dáva aj do [`crate::odolnost::pocitadla`] (riadok `FILM_SIET`).
//! - **Zapojené** (H54): prúd LÝRY (HLS, rozsahy), S3, plagáty; **H59:** aj IPTV (Xtream, M3U, XMLTV), Doplnky,
//!   služba sledovania pozretého (aj Moje zoznamy) a počasie. Rozhrania, ktoré odpoveď len odovzdajú ďalej,
//!   berú krátke telo cez [`Telo::kratke_do_pamate`] – zahodené neprečítané by spojenie zavrelo.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::http::{self, Chyba, Hlavicka, Metoda, Nastavenie, Prud, Ramec, Url, Verzia};

/// Najviac nečinných spojení na jeden kľúč (schéma, hostiteľ, port, SNI).
pub const NA_HOSTITELA: usize = 4;
/// Najviac nečinných spojení v bazéne spolu.
pub const SPOLU: usize = 16;
/// Najdlhšia nečinnosť spojenia v bazéne.
pub const NECINNOST: Duration = Duration::from_secs(30);
/// Rezerva pred časom nečinnosti servera (`Keep-Alive: timeout=`) – zahodiť skôr, ako ho zavrie server.
pub const REZERVA: Duration = Duration::from_secs(1);
/// Kapacita čítačky spojenia (ako [`http::ziadaj_s`]).
const CITACKA: usize = 16 * 1024;

/// Kľúč spojenia – spojenie sa použije znova len pre ten istý kľúč. `Debug` meno servera nevypíše.
#[derive(Clone, PartialEq, Eq)]
pub struct Kluc {
    pub zabezpecene: bool,
    pub hostitel: String,
    pub port: u16,
    /// meno servera v TLS (SNI) a v overení certifikátu – `None` pri `http://`
    pub sni: Option<String>,
}

impl Kluc {
    /// Kľúč adresy (pri `https://` je SNI hostiteľ – tak ho posiela [`http::otvor`]).
    pub fn z(url: &Url) -> Kluc {
        Kluc {
            zabezpecene: url.zabezpecene,
            hostitel: url.hostitel.clone(),
            port: url.port,
            sni: url.zabezpecene.then(|| url.hostitel.clone()),
        }
    }
}

impl std::fmt::Debug for Kluc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kluc({}, port {})", if self.zabezpecene { "https" } else { "http" }, self.port)
    }
}

/// Nečinné spojenie v bazéne.
struct Necinne {
    kluc: Kluc,
    r: BufReader<Prud>,
    /// zahodiť od tohto času
    do_: Instant,
}

/// Počty spojení bazéna (súčet od štartu procesu; rozdiel – [`StavBazena::od`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StavBazena {
    /// nadviazané nové spojenia (TCP, pri `https://` aj výmena TLS)
    pub nove: u64,
    /// požiadavky odoslané na znovu použitom spojení (s prijatou hlavičkou odpovede)
    pub znova: u64,
    /// zavreté spojenia: nečinné (čas, server ho zavrel, nad limit), po odpovedi nevrátené (`close`, neprečítané
    /// telo, chyba) a zlyhané
    pub zahodene: u64,
}

impl StavBazena {
    /// Rozdiel od skoršieho stavu `zaciatok`.
    pub fn od(&self, zaciatok: &StavBazena) -> StavBazena {
        StavBazena {
            nove: self.nove.saturating_sub(zaciatok.nove),
            znova: self.znova.saturating_sub(zaciatok.znova),
            zahodene: self.zahodene.saturating_sub(zaciatok.zahodene),
        }
    }
}

/// Bazén trvalých spojení (pravidlá v hlavičke modulu). V prevádzke jeden na proces ([`spolocny`]).
pub struct Bazen {
    necinne: Mutex<Vec<Necinne>>,
    na_hostitela: usize,
    spolu: usize,
    necinnost: Duration,
    nove: AtomicU64,
    znova: AtomicU64,
    zahodene: AtomicU64,
}

impl std::fmt::Debug for Bazen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bazen({} nečinných, {:?})", self.necinnych(), self.stav())
    }
}

static SPOLOCNY: Bazen = Bazen::novy(NA_HOSTITELA, SPOLU, NECINNOST);

/// Spoločný bazén procesu (plagáty, S3, HLS – spojenia na ten istý server si podávajú).
pub fn spolocny() -> &'static Bazen {
    &SPOLOCNY
}

impl Bazen {
    /// Bazén s limitmi: `na_hostitela` a `spolu` nečinných spojení, `necinnost` najdlhšie (0 = bez bazéna).
    pub const fn novy(na_hostitela: usize, spolu: usize, necinnost: Duration) -> Bazen {
        Bazen {
            necinne: Mutex::new(Vec::new()),
            na_hostitela,
            spolu,
            necinnost,
            nove: AtomicU64::new(0),
            znova: AtomicU64::new(0),
            zahodene: AtomicU64::new(0),
        }
    }

    /// Počty spojení.
    pub fn stav(&self) -> StavBazena {
        StavBazena {
            nove: self.nove.load(Ordering::Relaxed),
            znova: self.znova.load(Ordering::Relaxed),
            zahodene: self.zahodene.load(Ordering::Relaxed),
        }
    }

    /// Počet nečinných spojení práve v bazéne.
    pub fn necinnych(&self) -> usize {
        self.zamkni().len()
    }

    /// Zavrie všetky nečinné spojenia (napr. po zmene siete).
    pub fn vyprazdni(&self) {
        let von = std::mem::take(&mut *self.zamkni());
        self.zahod(von.len());
    }

    /// **H117:** zavrie nečinné spojenia kľúča `kluc` (jedno z nich zistilo mŕtvu cestu – ostatné sú rovnako staré).
    pub fn zahod_kluc(&self, kluc: &Kluc) -> usize {
        let von: Vec<Necinne> = {
            let mut v = self.zamkni();
            let (von, ostava) = std::mem::take(&mut *v).into_iter().partition(|n| n.kluc == *kluc);
            *v = ostava;
            von
        };
        self.zahod(von.len());
        von.len()
    }

    fn zamkni(&self) -> MutexGuard<'_, Vec<Necinne>> {
        self.necinne.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn zahod(&self, n: usize) {
        self.zahodene.fetch_add(n as u64, Ordering::Relaxed);
    }

    /// Vyberie z `v` spojenia, ktorým uplynul čas (zavrú sa až mimo zámku).
    fn uprac(v: &mut Vec<Necinne>, teraz: Instant) -> Vec<Necinne> {
        let mut von = Vec::new();
        let mut i = 0;
        while i < v.len() {
            if teraz >= v[i].do_ {
                von.push(v.remove(i));
            } else {
                i += 1;
            }
        }
        von
    }

    /// Živé nečinné spojenie pre kľúč – naposledy vrátené (najskôr ešte otvorené) ako prvé.
    fn vezmi(&self, kluc: &Kluc) -> Option<BufReader<Prud>> {
        loop {
            let (kandidat, stare) = {
                let mut v = self.zamkni();
                if v.is_empty() {
                    return None;
                }
                let stare = Self::uprac(&mut v, Instant::now());
                let i = v.iter().rposition(|n| n.kluc == *kluc);
                (i.map(|i| v.remove(i)), stare)
            };
            self.zahod(stare.len());
            drop(stare);
            let n = kandidat?;
            if zije(&n.r) {
                return Some(n.r);
            }
            self.zahod(1);
        }
    }

    /// Vráti spojenie po úplnej odpovedi; nad limit sa zavrie najstaršie (najprv toho istého kľúča).
    fn vloz(&self, kluc: Kluc, r: BufReader<Prud>, plati: Duration) {
        let plati = plati.min(self.necinnost);
        // limit 0 = bez bazéna
        if self.na_hostitela == 0 || self.spolu == 0 || plati.is_zero() {
            self.zahod(1);
            return;
        }
        let teraz = Instant::now();
        let von = {
            let mut v = self.zamkni();
            let mut von = Self::uprac(&mut v, teraz);
            if v.iter().filter(|n| n.kluc == kluc).count() >= self.na_hostitela
                && let Some(i) = v.iter().position(|n| n.kluc == kluc)
            {
                von.push(v.remove(i));
            }
            v.push(Necinne { kluc, r, do_: teraz + plati });
            while v.len() > self.spolu {
                von.push(v.remove(0));
            }
            von
        };
        self.zahod(von.len());
    }

    /// Pošle požiadavku na spojenie `r` a prečíta hlavičku odpovede. Chyba: (`chyba`, `mrtve`) – `mrtve` = spojenie
    /// skončilo pred prvým bajtom odpovede (server ho medzitým zavrel).
    #[allow(clippy::too_many_arguments)]
    fn posli(
        &'static self,
        mut r: BufReader<Prud>,
        kluc: Kluc,
        metoda: Metoda,
        url: &Url,
        poziadavka: &[u8],
        necinnost: Option<Duration>,
        znova: bool,
    ) -> Result<Odpoved, (Chyba, bool)> {
        let hlavicka = hlavicka_odpovede(&mut r, poziadavka, necinnost).and_then(|(h, v)| {
            http::ramec_pre(&h, metoda).map(|ramec| (h, v, ramec)).map_err(|e| (e, false))
        });
        let (hlavicka, verzia, ramec) = match hlavicka {
            Ok(x) => x,
            Err(e) => {
                self.zahod(1);
                return Err(e);
            }
        };
        if znova {
            self.znova.fetch_add(1, Ordering::Relaxed);
        }
        let vratit = trvale_po(verzia, &hlavicka, ramec, self.necinnost).map(|p| (kluc, p));
        let sada = match r.get_ref() {
            Prud::Tls(t) => Some(t.sada),
            Prud::Tcp(_) => None,
        };
        Ok(Odpoved {
            hlavicka,
            telo: Telo {
                // H115: telo do konca spojenia cez TLS bez close_notify je neúplné
                telo: Some(http::Telo::nove(r, ramec).s_kontrolou_konca(http::skratene_spojenie)),
                ramec,
                bazen: self,
                vratit,
                pokazene: false,
            },
            url: url.clone(),
            znova,
            sada,
        })
    }
}

/// Prerušené spojenie (server ho zavrel): po ňom sa GET a HEAD smú raz zopakovať na novom spojení. **H117:** aj
/// sieť či hostiteľ nedostupný (`ENETUNREACH`, `EHOSTUNREACH`, `ENETDOWN`) – nečinné spojenie má starú cestu (zmena
/// siete, susedná položka ARP, smerovač zabudol spojenie); nové spojenie sa nadviaže znova (alebo zlyhá hneď pri
/// nadväzovaní – vtedy volajúci vie, že nič neodišlo). Čas vypršal nie – server mohol žiadosť spracúvať.
fn prerusene(e: &io::Error) -> bool {
    use io::ErrorKind as K;
    matches!(
        e.kind(),
        K::ConnectionReset
            | K::ConnectionAborted
            | K::BrokenPipe
            | K::UnexpectedEof
            | K::NotConnected
            | K::HostUnreachable
            | K::NetworkUnreachable
            | K::NetworkDown
    )
}

/// **H117:** posledné zlyhanie požiadavky bazéna v tomto vlákne (pre presný druh v zázname – len čísla a príznaky).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PopisZlyhania {
    /// zlyhalo znovu použité spojenie z bazéna (bez zopakovania – napr. čas vypršal)
    pub znova: bool,
    /// znovu použité spojenie zlyhalo (mŕtve) a požiadavka išla raz na novom spojení – zlyhalo aj to
    pub opakovane: bool,
    /// ako dlho požiadavka trvala do chyby (ms)
    pub ms: u64,
}

thread_local! {
    static POSLEDNE: std::cell::Cell<Option<PopisZlyhania>> = const { std::cell::Cell::new(None) };
}

/// **H117:** popis posledného zlyhania [`ziadaj`] v tomto vlákne (po prečítaní `None`).
pub fn posledne_zlyhanie() -> Option<PopisZlyhania> {
    POSLEDNE.with(|p| p.take())
}

/// Zápis požiadavky a hlavička odpovede. Koniec spojenia pred prvým bajtom = tá istá chyba ako bez bazéna
/// ([`crate::odolnost::KONIEC_V_HLAVICKE`] – H52 ju berie ako dočasnú).
fn hlavicka_odpovede(
    r: &mut BufReader<Prud>,
    poziadavka: &[u8],
    necinnost: Option<Duration>,
) -> Result<(Hlavicka, Verzia), (Chyba, bool)> {
    if let Some(d) = necinnost {
        let t = r.get_ref().tcp();
        t.set_read_timeout(Some(d))
            .and_then(|_| t.set_write_timeout(Some(d)))
            .map_err(|e| (e.into(), true))?;
    }
    let w = r.get_mut();
    if let Err(e) = w.write_all(poziadavka).and_then(|_| w.flush()) {
        let mrtve = prerusene(&e);
        return Err((Chyba::Spojenie(e), mrtve));
    }
    loop {
        match r.fill_buf() {
            Ok([]) => {
                return Err((Chyba::Poskodena(crate::odolnost::KONIEC_V_HLAVICKE), true));
            }
            Ok(_) => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                let mrtve = prerusene(&e);
                return Err((Chyba::Spojenie(e), mrtve));
            }
        }
    }
    http::precitaj_hlavicku_s_verziou(r).map_err(|e| (e, false))
}

/// Je nečinné spojenie ešte použiteľné? Čítačka aj TLS bez zvyšku, server ho nezavrel a nič neposlal
/// (`peek` bez blokovania musí povedať „nič nečaká“).
fn zije(r: &BufReader<Prud>) -> bool {
    if !r.buffer().is_empty() {
        return false;
    }
    if let Prud::Tls(t) = r.get_ref()
        && !t.bez_zvysku()
    {
        return false;
    }
    let s = r.get_ref().tcp();
    if s.set_nonblocking(true).is_err() {
        return false;
    }
    let mut b = [0u8; 1];
    let pozri = s.peek(&mut b);
    let spat = s.set_nonblocking(false).is_ok();
    spat && matches!(pozri, Err(e) if e.kind() == io::ErrorKind::WouldBlock)
}

/// **Smie spojenie po tejto odpovedi ostať otvorené** (RFC 9112 9.3)? `Some(čas)` = ako dlho smie byť nečinné
/// (najviac `najviac`, skôr podľa `Keep-Alive: timeout=` mínus [`REZERVA`]); `None` = zavrieť: `close` v poli
/// `Connection`, HTTP/1.0 bez `keep-alive`, „ICY“, 101 (iný protokol), telo do konca spojenia, `Keep-Alive: max=0`.
pub fn trvale_po(verzia: Verzia, h: &Hlavicka, ramec: Ramec, najviac: Duration) -> Option<Duration> {
    if h.stav == 101 || ramec == Ramec::DoKonca {
        return None;
    }
    let volby: Vec<String> = h
        .pole_vsetky("connection")
        .map(|c| c.split(',').map(|x| x.trim().to_ascii_lowercase()).collect())
        .unwrap_or_default();
    if volby.iter().any(|v| v == "close") {
        return None;
    }
    match verzia {
        Verzia::Icy => return None,
        Verzia::Http10 if !volby.iter().any(|v| v == "keep-alive") => return None,
        _ => {}
    }
    let mut plati = najviac;
    if let Some(k) = h.pole_vsetky("keep-alive") {
        for p in k.split(',') {
            let (meno, hodnota) = p.split_once('=').unwrap_or((p, ""));
            let hodnota = hodnota.trim().trim_matches('"').parse::<u64>().ok();
            match (meno.trim().to_ascii_lowercase().as_str(), hodnota) {
                ("timeout", Some(s)) => plati = plati.min(Duration::from_secs(s).saturating_sub(REZERVA)),
                ("max", Some(0)) => return None,
                _ => {}
            }
        }
    }
    (!plati.is_zero()).then_some(plati)
}

/// Chyba požiadavky s údajom, či z nej už niečo mohlo prísť na server.
#[derive(Debug)]
pub struct Zlyhanie {
    pub chyba: Chyba,
    /// `false` len vtedy, keď z požiadavky na server isto nič neodišlo (spojenie sa nenadviazalo)
    pub odoslane: bool,
}

impl std::fmt::Display for Zlyhanie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.chyba.fmt(f)
    }
}

impl std::error::Error for Zlyhanie {}

impl From<Zlyhanie> for Chyba {
    fn from(z: Zlyhanie) -> Chyba {
        z.chyba
    }
}

/// Odpoveď z bazéna: hlavička a telo čítané prúdom. `Debug` adresu nevypíše (podpísaná adresa S3).
pub struct Odpoved {
    pub hlavicka: Hlavicka,
    pub telo: Telo,
    /// adresa požiadavky
    pub url: Url,
    /// spojenie bolo znovu použité z bazéna
    pub znova: bool,
    /// H56: dohodnutá šifrovacia sada spojenia `https://` (`None` pri `http://`)
    pub sada: Option<crate::tls::Sada>,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Odpoved({} {}, {:?}, znova {})",
            self.hlavicka.stav, self.hlavicka.dovod, self.telo, self.znova
        )
    }
}

/// Telo odpovede z bazéna (`Read`). Keď sa prečíta **celé** (čítanie vráti 0) – alebo pri zahodení, ak už celé je
/// (bez tela, dĺžka 0) –, spojenie sa vráti do bazéna; inak (neúplné, chyba, `close`) sa zavrie.
pub struct Telo {
    telo: Option<http::Telo<BufReader<Prud>>>,
    ramec: Ramec,
    bazen: &'static Bazen,
    /// kľúč a čas nečinnosti, ak spojenie smie ostať (`None` = zavrieť po tele)
    vratit: Option<(Kluc, Duration)>,
    /// čítanie zlyhalo – spojenie je v neznámom stave
    pokazene: bool,
}

impl std::fmt::Debug for Telo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Telo({:?}, trvalé {}, dočítané {})",
            self.ramec,
            self.vratit.is_some(),
            self.telo.is_none()
        )
    }
}

impl Telo {
    /// Ohraničenie tela.
    pub fn ramec(&self) -> Ramec {
        self.ramec
    }

    /// **H126 (nález H125 bod 4):** telo do konca spojenia, ktoré cez TLS skončilo bez close_notify – predvolene
    /// chyba [`http::TeloBezCloseNotify`] (S3, aktualizácie); [`http::KoniecBezCloseNotify::Prijat`] len pre
    /// nekritické zoznamy (IPTV M3U, XMLTV, EPG). Spojenie po takom tele do bazéna nejde nikdy.
    pub fn koniec_bez_close_notify(&mut self, k: http::KoniecBezCloseNotify) {
        if let Some(t) = self.telo.as_mut() {
            t.koniec_bez_close_notify(k);
        }
    }

    /// Telo je vybavené – prečítané celé (spojenie sa vrátilo do bazéna alebo zavrelo), alebo zahodené.
    pub fn docitane(&self) -> bool {
        self.telo.is_none()
    }

    /// Prečíta celé telo, najviac `najviac` bajtov – viac je chyba (spojenie sa potom zavrie).
    pub fn cele(&mut self, najviac: usize) -> io::Result<Vec<u8>> {
        let mut v = Vec::new();
        Read::by_ref(self).take(najviac as u64 + 1).read_to_end(&mut v)?;
        if v.len() > najviac {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "telo je väčšie, ako je dovolené"));
        }
        Ok(v)
    }

    /// Zahodí zvyšok tela, ak má najviac `najviac` bajtov (presmerovanie, chybová stránka) – spojenie sa tak smie
    /// vrátiť. Spojenie, ktoré ostať nesmie (`close`, telo do konca spojenia), sa nečíta, hneď zavrie. Vráti, či
    /// bolo telo dočítané.
    pub fn zahod_zvysok(&mut self, najviac: u64) -> bool {
        if self.vratit.is_none() {
            self.dokonci();
            return false;
        }
        let _ = io::copy(&mut Read::by_ref(self).take(najviac + 1), &mut io::sink());
        self.docitane()
    }

    /// **H59:** telo pre rozhranie, ktoré odpoveď len odovzdá ďalej (`Box<dyn Read>`) a krátku odpoveď
    /// (presmerovanie, chybová stránka, 404 doplnku, stav služby) často zahodí neprečítanú – spojenie by sa
    /// zavrelo. Telo s dĺžkou najviac `najviac` bajtov (aj po kúskoch, bez tela) sa prečíta hneď do pamäte
    /// a spojenie sa vráti do bazéna; obsah ostane ten istý. Dlhšie telo a telo do konca spojenia ostanú prúdom
    /// (pri kúskoch nad limit začiatok z pamäte, zvyšok zo spojenia) – spojenie sa vráti až po dočítaní.
    pub fn kratke_do_pamate(mut self, najviac: u64) -> io::Result<Box<dyn Read + Send>> {
        match self.ramec {
            Ramec::Dlzka(n) if n > najviac => return Ok(Box::new(self)),
            Ramec::DoKonca => return Ok(Box::new(self)),
            _ => {}
        }
        let mut v = Vec::new();
        Read::by_ref(&mut self).take(najviac + 1).read_to_end(&mut v)?;
        if self.docitane() {
            Ok(Box::new(io::Cursor::new(v)))
        } else {
            Ok(Box::new(io::Cursor::new(v).chain(self)))
        }
    }

    /// Koniec tela: spojenie do bazéna (celé, bez zvyšku, trvalé), inak zavrieť.
    fn dokonci(&mut self) {
        let Some(t) = self.telo.take() else { return };
        match self.vratit.take() {
            Some((kluc, plati)) if !self.pokazene && t.dokoncene() && t.vnutro().buffer().is_empty() => {
                self.bazen.vloz(kluc, t.do_vnutra(), plati);
            }
            _ => self.bazen.zahod(1),
        }
    }
}

impl Read for Telo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(t) = self.telo.as_mut() else { return Ok(0) };
        match t.read(buf) {
            Ok(0) if !buf.is_empty() => {
                self.dokonci();
                Ok(0)
            }
            Ok(n) => Ok(n),
            Err(e) => {
                if e.kind() != io::ErrorKind::Interrupted {
                    self.pokazene = true;
                }
                Err(e)
            }
        }
    }
}

impl Drop for Telo {
    fn drop(&mut self) {
        self.dokonci();
    }
}

/// **Požiadavka cez bazén:** GET a HEAD vezmú živé nečinné spojenie s tým istým kľúčom (a po jeho zlyhaní pred
/// odpoveďou raz nové), ostatné metódy vždy nové; preklad mena (`preloz`) a výmena TLS len pri novom spojení.
/// Presmerovania sa nenasledujú (rozhodne volajúci – [`Telo::zahod_zvysok`] pred ďalšou požiadavkou).
/// `https://` bez [`Nastavenie::overenie`] → [`Chyba::Zabezpecene`] (nič neodišlo).
pub fn ziadaj(
    bazen: &'static Bazen,
    metoda: Metoda,
    url: &Url,
    navyse: &[(&str, &str)],
    telo: Option<&[u8]>,
    preloz: &mut dyn FnMut(&str) -> Result<Vec<IpAddr>, Chyba>,
    nastavenie: &Nastavenie<'_>,
) -> Result<Odpoved, Zlyhanie> {
    if url.zabezpecene && nastavenie.overenie.is_none() {
        return Err(Zlyhanie { chyba: Chyba::Zabezpecene(url.to_string()), odoslane: false });
    }
    let kluc = Kluc::z(url);
    let poziadavka = http::ziadost_trvala(metoda, url, navyse, telo);
    let od = Instant::now();
    // H117: popis zlyhania pre záznam volajúceho (znovu použité spojenie, zopakované, čas)
    let popis = |znova: bool, opakovane: bool| {
        let ms = od.elapsed().as_millis() as u64;
        POSLEDNE.with(|p| p.set(Some(PopisZlyhania { znova, opakovane, ms })));
    };
    let mut opakovane = false;
    // H117: PUT je idempotentný aj s telom (RFC 9110 9.2.2) – smie na znovu použité spojenie a raz znova na nové
    let bezpecna = match metoda {
        Metoda::Get | Metoda::Head => telo.is_none(),
        Metoda::Put => true,
        _ => false,
    };
    if bezpecna && let Some(r) = bazen.vezmi(&kluc) {
        match bazen.posli(r, kluc.clone(), metoda, url, &poziadavka, Some(nastavenie.necinnost), true) {
            Ok(o) => return Ok(o),
            // server spojenie medzitým zavrel (H117: alebo jeho cesta neplatí) – raz na novom spojení (RFC 9112
            // 9.3.1, RFC 9110 9.2.2); ostatné nečinné spojenia kľúča sú rovnako staré – preč
            Err((_, true)) => {
                opakovane = true;
                bazen.zahod_kluc(&kluc);
            }
            Err((chyba, false)) => {
                popis(true, false);
                return Err(Zlyhanie { chyba, odoslane: true });
            }
        }
    }
    let prud = match http::otvor(url, preloz, nastavenie) {
        Ok(p) => p,
        Err(chyba) => {
            popis(false, opakovane);
            return Err(Zlyhanie { chyba, odoslane: false });
        }
    };
    bazen.nove.fetch_add(1, Ordering::Relaxed);
    let r = BufReader::with_capacity(CITACKA, prud);
    bazen.posli(r, kluc, metoda, url, &poziadavka, None, false).map_err(|(chyba, _)| {
        popis(false, opakovane);
        Zlyhanie { chyba, odoslane: true }
    })
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    // ------------------------------------------------------------------------------- bez siete

    fn hlavicka(polia: &[(&str, &str)]) -> Hlavicka {
        let polia = polia.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.to_string())).collect();
        Hlavicka { stav: 200, dovod: "OK".into(), polia }
    }

    #[test]
    fn kedy_spojenie_ostane() {
        let n = NECINNOST;
        let d = Ramec::Dlzka(5);
        let t = |v: Verzia, p: &[(&str, &str)], r: Ramec| trvale_po(v, &hlavicka(p), r, n);
        assert_eq!(t(Verzia::Http11, &[], d), Some(n), "HTTP/1.1 je predvolene trvalé");
        assert_eq!(t(Verzia::Http11, &[], Ramec::Kusy), Some(n));
        assert_eq!(t(Verzia::Http11, &[], Ramec::Ziadne), Some(n));
        assert_eq!(t(Verzia::Http11, &[], Ramec::DoKonca), None, "telo do konca spojenia");
        assert_eq!(t(Verzia::Http11, &[("Connection", "close")], d), None);
        assert_eq!(t(Verzia::Http11, &[("Connection", "Keep-Alive, CLOSE")], d), None, "voľby bez veľkosti");
        assert_eq!(t(Verzia::Http10, &[], d), None, "HTTP/1.0 bez keep-alive");
        assert_eq!(t(Verzia::Http10, &[("Connection", "keep-alive")], d), Some(n));
        assert_eq!(t(Verzia::Icy, &[("Connection", "keep-alive")], d), None);
        let kt = |k: &str| t(Verzia::Http11, &[("Keep-Alive", k)], d);
        assert_eq!(kt("timeout=5, max=100"), Some(Duration::from_secs(4)), "Apache: 5 s mínus rezerva");
        assert_eq!(kt("timeout=600"), Some(n), "najviac 30 s");
        assert_eq!(kt("timeout=1"), None, "kratšie ako rezerva – nevracia sa");
        assert_eq!(kt("max=0"), None);
        assert_eq!(kt("timeout=\"x\", nieco"), Some(n), "nezrozumiteľné sa nevšíma");
        let mut h = hlavicka(&[]);
        h.stav = 101;
        assert_eq!(trvale_po(Verzia::Http11, &h, Ramec::Ziadne, n), None, "iný protokol");
    }

    #[test]
    fn kluc_a_debug_bez_mena() {
        let a = Kluc::z(&Url::rozober("https://Media.Priklad.sk/x").unwrap());
        assert_eq!((a.port, a.sni.as_deref()), (443, Some("media.priklad.sk")));
        assert_ne!(a, Kluc::z(&Url::rozober("http://media.priklad.sk:443/").unwrap()), "iná schéma");
        assert_ne!(a, Kluc::z(&Url::rozober("https://media.priklad.sk:8443/").unwrap()), "iný port");
        assert_eq!(
            a,
            Kluc::z(&Url::rozober("https://media.priklad.sk/iny?q=1").unwrap()),
            "iná cesta – to isté"
        );
        assert_eq!(Kluc::z(&Url::rozober("http://h/").unwrap()).sni, None);
        assert!(!format!("{a:?}").contains("priklad"), "{a:?}");
        let b = Bazen::novy(1, 1, NECINNOST);
        assert!(format!("{b:?}").starts_with("Bazen(0 nečinných"));
    }

    #[test]
    fn https_bez_overenia_ani_z_bazena() {
        let b: &'static Bazen = Box::leak(Box::new(Bazen::novy(4, 16, NECINNOST)));
        let u = Url::rozober("https://h.test/x").unwrap();
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!("nič sa neprekladá") };
        let e = ziadaj(b, Metoda::Get, &u, &[], None, &mut preloz, &Nastavenie::default()).unwrap_err();
        assert!(matches!(e.chyba, Chyba::Zabezpecene(_)) && !e.odoslane);
    }

    // ------------------------------------------------------------------- miestny server (127.0.0.1)

    /// Čo server urobí s požiadavkou: odpoveď (bajty) a či potom spojenie zavrie; prázdna odpoveď so zavretím =
    /// zavrie bez odpovede.
    type Obsluha = dyn Fn(usize, &str) -> (Vec<u8>, bool) + Send + Sync;

    struct Server {
        port: u16,
        spojeni: Arc<AtomicUsize>,
        poziadaviek: Arc<AtomicUsize>,
    }

    impl Server {
        fn spojeni(&self) -> usize {
            self.spojeni.load(Ordering::SeqCst)
        }
        fn poziadaviek(&self) -> usize {
            self.poziadaviek.load(Ordering::SeqCst)
        }
        fn url(&self, cesta: &str) -> Url {
            Url::rozober(&format!("http://127.0.0.1:{}{cesta}", self.port)).unwrap()
        }
    }

    /// Server HTTP/1.1 s trvalými spojeniami: na spojení číta požiadavky za sebou (`obsluha(poradie, riadok)`),
    /// požiadavku s `Connection: close` zavrie po odpovedi. Každé spojenie vo vlastnom vlákne.
    fn server(obsluha: Arc<Obsluha>) -> Server {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (spojeni, poziadaviek) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (sp, po) = (spojeni.clone(), poziadaviek.clone());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                sp.fetch_add(1, Ordering::SeqCst);
                let (o, po) = (obsluha.clone(), po.clone());
                std::thread::spawn(move || obsluz(s, &*o, &po));
            }
        });
        Server { port, spojeni, poziadaviek }
    }

    fn obsluz(s: TcpStream, obsluha: &Obsluha, poziadaviek: &AtomicUsize) {
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut s = s;
        for i in 0.. {
            let mut prvy = String::new();
            let mut zavriet = false;
            let mut dlzka = 0;
            loop {
                let mut riadok = String::new();
                if r.read_line(&mut riadok).unwrap_or(0) == 0 {
                    return;
                }
                let riadok = riadok.trim_end();
                if riadok.is_empty() {
                    break;
                }
                let male = riadok.to_ascii_lowercase();
                zavriet |= male == "connection: close";
                if let Some(d) = male.strip_prefix("content-length: ") {
                    dlzka = d.parse().unwrap();
                }
                if prvy.is_empty() {
                    prvy = riadok.to_string();
                }
            }
            // telo požiadavky (POST) – inak by sa čítalo ako ďalšia požiadavka
            if r.read_exact(&mut vec![0u8; dlzka]).is_err() {
                return;
            }
            poziadaviek.fetch_add(1, Ordering::SeqCst);
            let (odpoved, zavri) = obsluha(i, &prvy);
            if !odpoved.is_empty() && s.write_all(&odpoved).is_err() {
                return;
            }
            if zavri || zavriet {
                let _ = s.shutdown(std::net::Shutdown::Both);
                return;
            }
        }
    }

    fn ok(telo: &str) -> Vec<u8> {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{telo}", telo.len()).into_bytes()
    }

    fn novy_bazen(na_hostitela: usize, spolu: usize, necinnost: Duration) -> &'static Bazen {
        Box::leak(Box::new(Bazen::novy(na_hostitela, spolu, necinnost)))
    }

    fn get(b: &'static Bazen, u: &Url) -> Result<Odpoved, Zlyhanie> {
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!("číselná adresa") };
        ziadaj(b, Metoda::Get, u, &[], None, &mut preloz, &Nastavenie::default())
    }

    fn get_text(b: &'static Bazen, u: &Url) -> String {
        String::from_utf8(get(b, u).unwrap().telo.cele(1 << 20).unwrap()).unwrap()
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn desat_poziadaviek_jedno_spojenie() {
        let s = server(Arc::new(|i, r: &str| (ok(&format!("{i}:{}", r.split(' ').nth(1).unwrap())), false)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        for k in 0..10 {
            assert_eq!(get_text(b, &s.url(&format!("/p{k}"))), format!("{k}:/p{k}"));
        }
        assert_eq!((s.spojeni(), s.poziadaviek()), (1, 10), "10 požiadaviek = 1 spojenie");
        assert_eq!(b.stav(), StavBazena { nove: 1, znova: 9, zahodene: 0 });
        assert_eq!(b.necinnych(), 1);
        b.vyprazdni();
        assert_eq!((b.necinnych(), b.stav().zahodene), (0, 1));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn kusky_chunked_na_jednom_spojeni() {
        let s = server(Arc::new(|i, _: &str| {
            let t = format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n{:x}\r\n{}\r\n0\r\nZaver: x\r\n\r\n",
                i + 1,
                "z".repeat(i + 1)
            );
            (t.into_bytes(), false)
        }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        for i in 0..5 {
            assert_eq!(get_text(b, &s.url("/k")), format!("abc{}", "z".repeat(i + 1)));
        }
        assert_eq!(s.spojeni(), 1);
        assert_eq!(b.stav().znova, 4);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn server_zavrel_necinne_get_sa_raz_zopakuje() {
        // druhá požiadavka na spojení: server ju prečíta a spojenie zavrie bez odpovede (zavrel ho „medzitým“)
        let s = server(Arc::new(|i, _: &str| if i == 0 { (ok("prva"), false) } else { (Vec::new(), true) }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        assert_eq!(get_text(b, &s.url("/a")), "prva");
        let o = get(b, &s.url("/b")).expect("GET sa po zavretom spojení zopakuje na novom");
        assert!(!o.znova, "odpoveď prišla na novom spojení");
        drop(o);
        assert_eq!((s.spojeni(), s.poziadaviek()), (2, 3), "zavreté + jedno opakovanie");
        assert_eq!(b.stav().nove, 2);
        assert!(b.stav().zahodene >= 1);
    }

    /// **H117:** mŕtve nečinné spojenie (aj sieť či hostiteľ nedostupný – stará cesta) → GET raz na novom spojení
    /// a ostatné nečinné spojenia toho istého kľúča preč (rovnako staré); popis zlyhania pre záznam volajúceho.
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn mrtve_necinne_zahodi_aj_ostatne_toho_kluca_h117() {
        use io::ErrorKind as K;
        for k in
            [K::HostUnreachable, K::NetworkUnreachable, K::NetworkDown, K::ConnectionReset, K::UnexpectedEof]
        {
            assert!(prerusene(&io::Error::from(k)), "{k:?}");
        }
        assert!(!prerusene(&io::Error::from(K::TimedOut)), "server mohol žiadosť spracúvať");
        let s = server(Arc::new(|i, _: &str| if i == 0 { (ok("x"), false) } else { (Vec::new(), true) }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let o: Vec<_> = (0..3).map(|_| get(b, &s.url("/a")).unwrap()).collect();
        for mut x in o {
            assert_eq!(x.telo.cele(10).unwrap(), b"x");
        }
        assert_eq!(b.necinnych(), 3, "tri nečinné spojenia toho istého servera");
        let mut o = get(b, &s.url("/b")).expect("GET po mŕtvom spojení raz na novom");
        assert!(!o.znova);
        assert_eq!(o.telo.cele(10).unwrap(), b"x");
        drop(o);
        assert_eq!(b.necinnych(), 1, "staré spojenia kľúča preč – ostalo len nové");
        assert_eq!(s.spojeni(), 4);
        let _ = posledne_zlyhanie();
        // zlyhá aj nové spojenie → popis: zopakované, nie znovu použité
        let z2 = server(Arc::new(|_, _: &str| (Vec::new(), true)));
        let e = get(b, &z2.url("/c")).unwrap_err();
        assert!(e.odoslane);
        let p = posledne_zlyhanie().expect("popis");
        assert!(!p.znova && !p.opakovane, "{p:?}");
        assert_eq!(posledne_zlyhanie(), None, "popis sa číta raz");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn server_zavrel_hned_skuska_zivosti() {
        // server zavrie spojenie hneď po odpovedi (bez „Connection: close“) – skúška živosti ho pozná
        let s = server(Arc::new(|_, _: &str| (ok("x"), true)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        assert_eq!(get_text(b, &s.url("/")), "x");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(get_text(b, &s.url("/")), "x");
        assert_eq!((s.spojeni(), s.poziadaviek()), (2, 2), "na mŕtve spojenie sa nič neposlalo");
        assert_eq!(b.stav().znova, 0);
    }

    /// **H117:** PUT (S3 hlásenie priebehu každých 10 s) ide na nečinné spojenie – bez nového TCP a TLS; spojenie,
    /// ktoré server medzitým zavrel, ide preč a PUT ide na nové (telo celé).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn put_berie_necinne_spojenie_h117() {
        let s = server(Arc::new(|i, _: &str| (ok("ok"), i == 1)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!() };
        let mut put = |b, u: &Url| {
            ziadaj(b, Metoda::Put, u, &[], Some(b"{\"a\":1}"), &mut preloz, &Nastavenie::default())
        };
        assert_eq!(get_text(b, &s.url("/g")), "ok");
        let mut o = put(b, &s.url("/p")).unwrap();
        assert!(o.znova, "PUT na nečinnom spojení");
        assert_eq!(o.telo.cele(10).unwrap(), b"ok");
        drop(o);
        assert_eq!(s.spojeni(), 1);
        // server po 2. odpovedi spojenie zavrel (bez Connection: close) – ďalší PUT raz na novom, telo celé
        std::thread::sleep(Duration::from_millis(50));
        let mut o = put(b, &s.url("/p")).unwrap();
        assert_eq!(o.telo.cele(10).unwrap(), b"ok");
        assert_eq!((s.spojeni(), s.poziadaviek()), (2, 3));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn post_neberie_necinne_a_neopakuje_sa() {
        let s = server(Arc::new(|_, _: &str| (ok("ok"), false)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        assert_eq!(get_text(b, &s.url("/g")), "ok");
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!() };
        let mut o =
            ziadaj(b, Metoda::Post, &s.url("/p"), &[], Some(b"{}"), &mut preloz, &Nastavenie::default())
                .unwrap();
        assert!(!o.znova);
        assert_eq!(o.telo.cele(10).unwrap(), b"ok");
        assert_eq!((s.spojeni(), b.necinnych()), (2, 2), "POST na novom spojení, po odpovedi vrátené");
        // server zavrie každé spojenie bez odpovede: POST ani nové GET sa neopakujú (nie je to znovu použité)
        let z = server(Arc::new(|_, _: &str| (Vec::new(), true)));
        let e = ziadaj(b, Metoda::Post, &z.url("/p"), &[], Some(b"{}"), &mut preloz, &Nastavenie::default())
            .unwrap_err();
        assert!(e.odoslane, "{e}");
        assert!(crate::odolnost::docasna_chyba_http(&e.chyba), "ako bez bazéna (H52): {e}");
        let e = get(b, &z.url("/g")).unwrap_err();
        assert!(e.odoslane);
        assert_eq!((z.spojeni(), z.poziadaviek()), (2, 2), "každá raz");
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn neuplne_precitane_telo_sa_nevrati() {
        let velke = "v".repeat(100_000);
        let s = server(Arc::new(move |_, _: &str| (ok(&velke), false)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let mut o = get(b, &s.url("/film")).unwrap();
        let mut kus = [0u8; 10];
        o.telo.read_exact(&mut kus).unwrap();
        assert!(!o.telo.docitane());
        drop(o);
        assert_eq!(b.necinnych(), 0, "zvyšok tela by sa čítal ako ďalšia odpoveď");
        assert_eq!(b.stav().zahodene, 1);
        // limit pri čítaní celého tela – tiež sa nevráti
        assert!(get(b, &s.url("/film")).unwrap().telo.cele(1000).is_err());
        assert_eq!(b.necinnych(), 0);
        assert_eq!(get_text(b, &s.url("/film")).len(), 100_000);
        assert_eq!((s.spojeni(), b.necinnych()), (3, 1));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn connection_close_od_servera() {
        // server pošle „Connection: close“, ale spojenie nechá otvorené – klient ho aj tak nesmie použiť znova
        let s = server(Arc::new(|_, _: &str| {
            (b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok".to_vec(), false)
        }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        assert_eq!(get_text(b, &s.url("/")), "ok");
        assert_eq!(b.necinnych(), 0);
        assert_eq!(get_text(b, &s.url("/")), "ok");
        assert_eq!(s.spojeni(), 2);
        assert_eq!(b.stav(), StavBazena { nove: 2, znova: 0, zahodene: 2 });
        // zvyšok tela spojenia, ktoré ostať nesmie, sa ani nečíta
        let mut o = get(b, &s.url("/")).unwrap();
        assert!(!o.telo.zahod_zvysok(1000) && o.telo.docitane());
        assert_eq!((b.necinnych(), b.stav().zahodene), (0, 3));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn cas_necinnosti() {
        let s = server(Arc::new(|_, _: &str| (ok("t"), false)));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, Duration::from_millis(400));
        assert_eq!(get_text(b, &s.url("/")), "t");
        assert_eq!(get_text(b, &s.url("/")), "t");
        assert_eq!(s.spojeni(), 1, "do 400 ms znova");
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(get_text(b, &s.url("/")), "t");
        assert_eq!(s.spojeni(), 2, "po čase nečinnosti nové spojenie");
        assert_eq!(b.stav(), StavBazena { nove: 2, znova: 1, zahodene: 1 });
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn head_a_bez_tela_sa_vratia_hned() {
        let s = server(Arc::new(|i, r: &str| {
            let t: &[u8] = if r.starts_with("HEAD") {
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nAccept-Ranges: bytes\r\n\r\n"
            } else if i % 2 == 1 {
                b"HTTP/1.1 204 No Content\r\n\r\n"
            } else {
                b"HTTP/1.1 304 Not Modified\r\nContent-Length: 50\r\n\r\n"
            };
            (t.to_vec(), false)
        }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!() };
        let o =
            ziadaj(b, Metoda::Head, &s.url("/f"), &[], None, &mut preloz, &Nastavenie::default()).unwrap();
        assert_eq!((o.hlavicka.pole("content-length"), o.telo.ramec()), (Some("1000"), Ramec::Ziadne));
        drop(o);
        assert_eq!(b.necinnych(), 1, "odpoveď na HEAD nemá telo – vráti sa bez čítania");
        assert_eq!(get(b, &s.url("/a")).unwrap().hlavicka.stav, 204);
        assert_eq!(get(b, &s.url("/b")).unwrap().hlavicka.stav, 304);
        assert_eq!((s.spojeni(), b.stav().znova), (1, 2));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn limity_na_hostitela_a_spolu() {
        let s1 = server(Arc::new(|_, _: &str| (ok("1"), false)));
        let s2 = server(Arc::new(|_, _: &str| (ok("2"), false)));
        let b = novy_bazen(2, 3, NECINNOST);
        // tri súbežné odpovede z jedného servera (každá na novom spojení), potom dočítané
        let mut o: Vec<Odpoved> = (0..3).map(|_| get(b, &s1.url("/")).unwrap()).collect();
        for x in &mut o {
            assert_eq!(x.telo.cele(10).unwrap(), b"1");
        }
        assert_eq!((s1.spojeni(), b.necinnych(), b.stav().zahodene), (3, 2, 1), "najviac 2 na hostiteľa");
        let mut o: Vec<Odpoved> = (0..2).map(|_| get(b, &s2.url("/")).unwrap()).collect();
        for x in &mut o {
            assert_eq!(x.telo.cele(10).unwrap(), b"2");
        }
        assert_eq!((s2.spojeni(), b.necinnych(), b.stav().zahodene), (2, 3, 2), "najviac 3 spolu");
        // ostal novší zo servera 1 a oba zo servera 2
        assert_eq!(get_text(b, &s1.url("/")), "1");
        assert_eq!(s1.spojeni(), 3);
        // bez bazéna (limit 0): vždy nové spojenie
        let nic = novy_bazen(0, 0, NECINNOST);
        get_text(nic, &s2.url("/"));
        get_text(nic, &s2.url("/"));
        assert_eq!((nic.necinnych(), nic.stav().znova, s2.spojeni()), (0, 0, 4));
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn presmerovanie_s_kratkym_telom_spojenie_necha() {
        let s = server(Arc::new(|i, _: &str| {
            if i == 0 {
                (
                    b"HTTP/1.1 302 Found\r\nLocation: /ciel\r\nContent-Length: 9\r\n\r\npresun...".to_vec(),
                    false,
                )
            } else {
                (ok("ciel"), false)
            }
        }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let mut o = get(b, &s.url("/stare")).unwrap();
        assert_eq!(o.hlavicka.stav, 302);
        assert!(o.telo.zahod_zvysok(64 << 10));
        let ciel = o.url.spoj(o.hlavicka.pole("location").unwrap()).unwrap();
        drop(o);
        assert_eq!(get_text(b, &ciel), "ciel");
        assert_eq!(s.spojeni(), 1);
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn kratke_telo_do_pamate_spojenie_necha() {
        // H59: 404 s krátkym telom, 302 po kúskoch, 204 bez tela – do pamäte, spojenie späť; dlhé ostane prúdom
        let dlhe = "d".repeat(5000);
        let s = server(Arc::new(move |i, _: &str| {
            let t = match i {
                0 => b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n\r\nnenajdene".to_vec(),
                1 => b"HTTP/1.1 302 Found\r\nLocation: /x\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n"
                    .to_vec(),
                2 => b"HTTP/1.1 204 No Content\r\n\r\n".to_vec(),
                3 => format!("HTTP/1.1 500 Chyba\r\nContent-Length: {}\r\n\r\n{dlhe}", dlhe.len()).into_bytes(),
                _ => b"HTTP/1.1 503 Chyba\r\nTransfer-Encoding: chunked\r\n\r\n6\r\nabcdef\r\n0\r\n\r\n".to_vec(),
            };
            (t, false)
        }));
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let citaj = |najviac: u64| {
            let mut r = get(b, &s.url("/")).unwrap().telo.kratke_do_pamate(najviac).unwrap();
            let necinnych = b.necinnych();
            let mut t = String::new();
            r.read_to_string(&mut t).unwrap();
            (t, necinnych)
        };
        assert_eq!(citaj(1024), ("nenajdene".into(), 1), "spojenie späť ešte pred čítaním");
        assert_eq!(citaj(1024), ("abc".into(), 1));
        assert_eq!(citaj(1024), (String::new(), 1));
        assert_eq!(citaj(1024), ("d".repeat(5000), 0), "dlhé telo prúdom – spojenie vráti až dočítanie");
        assert_eq!(b.necinnych(), 1);
        assert_eq!(citaj(4), ("abcdef".into(), 0), "kúsky nad limit: začiatok z pamäte, zvyšok prúdom");
        assert_eq!((s.spojeni(), b.necinnych(), b.stav().znova), (1, 1, 4));
    }

    /// Meranie (len informatívne, x86): 100 malých GET na miestny server – nové spojenie pre každú (`Connection:
    /// close`, ako pred H54) a cez bazén. `cargo test -p orchidea-siet --release -- --ignored --nocapture meranie`
    #[test]
    #[ignore = "meranie – spúšťa sa ručne"]
    fn meranie_100_get_http() {
        let telo = "p".repeat(2048);
        let s = server(Arc::new(move |_, _: &str| (ok(&telo), false)));
        let u = s.url("/plagat.jpg");
        let n = Nastavenie::default();
        let mut preloz = |_: &str| -> Result<Vec<IpAddr>, Chyba> { panic!() };
        let t = Instant::now();
        for _ in 0..100 {
            let mut o = http::ziadaj_raz(&u, &[], &mut preloz, &n).unwrap();
            assert_eq!(o.telo.cele(1 << 20).unwrap().len(), 2048);
        }
        let pred = t.elapsed();
        let b = novy_bazen(NA_HOSTITELA, SPOLU, NECINNOST);
        let t = Instant::now();
        for _ in 0..100 {
            assert_eq!(get(b, &u).unwrap().telo.cele(1 << 20).unwrap().len(), 2048);
        }
        let po = t.elapsed();
        println!(
            "H54 meranie HTTP 100× GET 2 KiB: pred {:.1} ms ({:.0} µs/ks), bazén {:.1} ms ({:.0} µs/ks), {:?}",
            pred.as_secs_f64() * 1e3,
            pred.as_secs_f64() * 1e4,
            po.as_secs_f64() * 1e3,
            po.as_secs_f64() * 1e4,
            b.stav()
        );
        assert_eq!(b.stav().nove, 1);
    }
}
