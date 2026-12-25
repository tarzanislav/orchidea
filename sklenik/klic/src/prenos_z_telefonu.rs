//! **H429 – prenos fotiek, hudby a videí z telefónu alebo PC v domácej sieti** (vlákno A, 25. 12. 2026; tvorivý
//! nápad z posudku Fable – fotorámik z mobilu, vlastník 4:14–4:26). Obrazovka TV (C `orchidea_tv::fotky_z_telefonu`)
//! ukáže kód QR s adresou krabičky a jednorazový kód; telefón alebo PC otvorí stránku krabičky (vlastné HTML a JS,
//! žiadne cudzie knižnice) a pošle súbory aj celé priečinky. Úložisko a mená: [`crate::albumy`].
//!
//! **Bezpečnosť a súkromie** (tie isté overené časti ako stránka nastavení H68/H92 – `api_tokeny.rs`):
//! - **len domáca sieť** – spojenie z verejnej adresy (aj 100.64/10) = 403 (`api_tokeny::klient_povoleny`), len na
//!   adresu, ktorú ukazuje TV; `Host` len adresa IP alebo `.local` (DNS rebinding); API len z vlastnej stránky
//!   (`Origin`, `Sec-Fetch-Site` – CSRF); prísny rozbor hlavičky (RFC 9112), lehota na hlavičku;
//! - **kód povinný** pri každej žiadosti API (hlavička `X-Orchidea-Kod`), 6 číslic z `/dev/urandom`, porovnanie
//!   v stálom čase, po [`api_tokeny::NAJVIAC_ZLYCH_KODOV`] zlých koniec; platí 10 min, **každý prijatý súbor či
//!   overenie predĺži platnosť o 10 min od poslednej činnosti** (dlhý prenos hudobnej zbierky sa nepreruší);
//! - **server beží len kým je okno na TV otvorené** (aj kvôli teplu); jedno spojenie naraz, nízka priorita, po
//!   každom súbore krátka pauza ([`PAUZA`]);
//! - nič sa neodosiela von; **mená súborov a priečinkov nikdy do denníka** – hostiteľ píše len počty a veľkosti;
//!   meno súboru z telefónu sa použije len ako pekné meno (na disku bezpečné meno – žiadna cesta z telefónu).
//!
//! **API** (JSON, verzia [`api_tokeny::VERZIA_API`]):
//! - `GET /` – stránka (bez kódu; jazyk TV);
//! - `GET /api/info` – krabička, platnosť, voľné miesto (po rezerve), limity, predvolené albumy, albumy na karte;
//! - `POST /api/prehlad` – `{album, subory:[{rel, meno, velkost, druh}], spolu?}` → `{uz_je:[…], zle:[…], volne}`
//!   (pokračovanie po prerušení: rovnaké pôvodné meno a veľkosť v tom istom priečinku = preskočiť); `spolu`
//!   (súhrn výberu) sa ukáže na TV;
//! - `POST /api/subor?album=&rel=&meno=` – telo = súbor (`Content-Length`, najviac 4 GiB − 1) → `{stav, druh, volne}`;
//! - `GET /api/strom?druh=` – strom albumov druhu (fotky, hudba, videa, stiahnute) a skryté albumy fotorámiku;
//! - `POST /api/zmaz` – `{druh, cesty, potvrdit}`: bez `potvrdit` len súhrn (čo a koľko – potvrdenie), s ním zmaže;
//! - `POST /api/fotoramik` – `{skryte:[…]}` albumy fotiek, ktoré fotorámik neukazuje.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use orchidea_media::json::Json;
use orchidea_tv::fotky_z_telefonu::{PoctyFotiek, PrehladPrenosu};
use orchidea_tv::texty::Jazyk;

use crate::albumy::{self, Ciel, Druh, Prijatie};
use crate::api_tokeny::{
    self as at, Kod, NAJVIAC_ZLYCH_KODOV, SLehotou, VERZIA_API, Ziadost, citaj_hlavicku, hostitel_povoleny,
    klient_povoleny, povod_povoleny,
};

/// Najdlhšie telo JSON (prehľad tisícov súborov naraz; stránka posiela po častiach).
pub const NAJVIAC_JSON: usize = 4 << 20;
/// Najmenšia rýchlosť tela, s ktorou sa ešte čaká (B/s) – lehota tela = lehota + dĺžka / rýchlosť.
pub const NAJMENSIA_RYCHLOST: u64 = 64 << 10;
/// Najdlhšie čakanie na telo jedného súboru.
pub const NAJDLHSIE_TELO: Duration = Duration::from_secs(60 * 60);
/// Pauza po každom prijatom súbore (chladný systém).
pub const PAUZA: Duration = Duration::from_millis(20);

/// Udalosť servera pre hostiteľa (len čísla – nikdy mená).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostPrenosu {
    /// telefón overil kód alebo pýta prehľad – platnosť sa predĺžila
    Aktivita,
    /// súčty prijatých súborov (po každom súbore; aj predĺženie platnosti)
    Pocty(PoctyFotiek),
    /// súhrn výberu pred prenosom
    Prehlad(PrehladPrenosu),
    /// zmazané (súbory, bajty)
    Zmazane(u64, u64),
    ZlyKod(u32),
    Zablokovane,
    Vyprsal,
    /// karta sa nedá otvoriť na zápis – server sa vypol
    Karta,
}

/// Koreň oddielu na zápis (karta pripojená, kým žije).
pub trait Otvoreny {
    /// koreň oddielu (v ňom `ORCHIDEA/`)
    fn zaklad(&self) -> &Path;
    /// voľné bajty (`None` = nevedno)
    fn volne(&self) -> Option<u64> {
        crate::sys::volne_bajty(&self.zaklad().to_string_lossy()).ok()
    }
}

/// Kam sa zapisuje: na krabičke 2. oddiel karty ([`KartaPrenosu`]), v skúškach priečinok ([`PriecinokPrenosu`]).
pub trait MiestoPrenosu: Send {
    fn otvor(&self) -> io::Result<Box<dyn Otvoreny>>;
}

impl Otvoreny for crate::s3::Otvorene {
    fn zaklad(&self) -> &Path {
        self.priecinok()
    }
}

/// 2. oddiel karty (dátový oddiel spúšťacieho disku – nikdy eMMC X96; ten istý výber ako Album H241).
#[derive(Debug)]
pub struct KartaPrenosu(pub crate::s3::OddielKarty);

impl MiestoPrenosu for KartaPrenosu {
    fn otvor(&self) -> io::Result<Box<dyn Otvoreny>> {
        Ok(Box::new(self.0.otvor_na_datovom("")?))
    }
}

/// Priečinok (skúšky) s voliteľne predstieraným voľným miestom.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct PriecinokPrenosu {
    pub cesta: PathBuf,
    pub volne: Option<u64>,
}

#[cfg_attr(not(test), allow(dead_code))]
struct OtvorenyPriecinok(PathBuf, Option<u64>);

impl Otvoreny for OtvorenyPriecinok {
    fn zaklad(&self) -> &Path {
        &self.0
    }
    fn volne(&self) -> Option<u64> {
        self.1
    }
}

impl MiestoPrenosu for PriecinokPrenosu {
    fn otvor(&self) -> io::Result<Box<dyn Otvoreny>> {
        std::fs::create_dir_all(&self.cesta)?;
        Ok(Box::new(OtvorenyPriecinok(self.cesta.clone(), self.volne)))
    }
}

/// Nastavenie servera.
#[derive(Debug, Clone)]
pub struct NastaveniePrenosu {
    /// porty HTTP v poradí (prvý voľný; 0 = ľubovoľný – skúšky)
    pub porty: Vec<u16>,
    pub meno: String,
    pub jazyk: Jazyk,
    /// lehota na hlavičku (telo súboru dostane viac podľa dĺžky)
    pub lehota: Duration,
    /// loopback len v skúškach
    pub loopback: bool,
    /// len spojenia na túto adresu (tú, ktorú ukazuje TV)
    pub adresa: Option<IpAddr>,
    /// pauza po súbore
    pub pauza: Duration,
}

impl NastaveniePrenosu {
    pub fn prevadzka(meno: String, jazyk: Jazyk, adresa: IpAddr) -> NastaveniePrenosu {
        NastaveniePrenosu {
            porty: at::PORTY_HTTP.to_vec(),
            meno,
            jazyk,
            lehota: at::LEHOTA_SPOJENIA,
            loopback: false,
            adresa: Some(adresa),
            pauza: PAUZA,
        }
    }
}

/// Bežiaci server – pri zániku sa vypne.
#[derive(Debug)]
pub struct ServerPrenosu {
    port: u16,
    stop: Arc<AtomicBool>,
    zobudene: bool,
    vlakno: Option<std::thread::JoinHandle<()>>,
}

impl ServerPrenosu {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Vypne server (zobudí čakanie na spojenie); nečaká na dokončenie prenosu.
    pub fn zastav(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if std::mem::replace(&mut self.zobudene, true) {
            return;
        }
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_secs(1),
        );
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn zastav_a_pockaj(mut self) {
        self.zastav();
        if let Some(v) = self.vlakno.take() {
            let _ = v.join();
        }
    }
}

impl Drop for ServerPrenosu {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Vstup žiadosti s lehotou, ktorú možno pre telo predĺžiť.
pub(crate) trait Vstup: Read {
    fn lehota_do(&mut self, koniec: Instant);
}

impl Vstup for SLehotou<'_> {
    fn lehota_do(&mut self, koniec: Instant) {
        self.koniec = koniec;
    }
}

impl<T: AsRef<[u8]>> Vstup for io::Cursor<T> {
    fn lehota_do(&mut self, _: Instant) {}
}

/// Odpoveď HTTP.
#[derive(Debug)]
pub(crate) struct Odpoved {
    pub(crate) stav: u16,
    druh: &'static str,
    pub(crate) telo: Vec<u8>,
}

impl Odpoved {
    fn json(stav: u16, mut polia: Vec<(String, Json)>) -> Odpoved {
        polia.insert(0, ("api".into(), Json::from(VERZIA_API)));
        Odpoved {
            stav,
            druh: "application/json; charset=utf-8",
            telo: Json::Objekt(polia).zapis().into_bytes(),
        }
    }

    fn chyba(stav: u16, kod: &str) -> Odpoved {
        Odpoved::json(stav, vec![("chyba".into(), Json::from(kod))])
    }
}

/// Hlavička odpovede – pevné polia; CSP ako stránka nastavení, navyše `img-src blob:` (prevod fotky HEIC na JPEG
/// v prehliadači cez obrázok zo súboru).
fn posli_odpoved(s: &mut TcpStream, o: &Odpoved) {
    let h = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
         img-src blob:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        o.stav,
        match o.stav {
            415 => "Unsupported Media Type",
            500 => "Internal Server Error",
            503 => "Service Unavailable",
            507 => "Insufficient Storage",
            s => at::dovod(s),
        },
        o.druh,
        o.telo.len()
    );
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(&o.telo);
    let _ = s.flush();
}

/// Dekódovanie `%XX` (a `+` = medzera) z časti dotazu na UTF-8; zlý zápis = `None`.
pub fn dekoduj_url(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
                v.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                v.push(b' ');
                i += 1;
            }
            x => {
                v.push(x);
                i += 1;
            }
        }
    }
    String::from_utf8(v).ok()
}

/// Hodnota parametra dotazu (`?a=1&b=2`).
fn parameter(cesta: &str, meno: &str) -> Option<String> {
    let dotaz = cesta.split_once('?')?.1;
    dotaz.split('&').find_map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (k == meno).then(|| dekoduj_url(v)).flatten()
    })
}

/// Čo po obslúžení spojenia.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Potom {
    Dalej,
    Koniec,
}

/// **A Fable D (bezpečnosť, 25. 12.):** ako často telo dlhého súboru ohlási hostiteľovi činnosť (platnosť kódu na TV).
pub const TIK_TELA: Duration = Duration::from_secs(60);

/// **A Fable D:** stráž tela súboru – (1) okno na TV zatvorené (`stop`) = čítanie tela skončí chybou (prenos sa
/// preruší, dočasný súbor sa zmaže – predtým rozbehnutý súbor dobiehal až hodinu po zatvorení okna, aj popri filme);
/// (2) raz za [`TIK_TELA`] ohlási súčty, aby TV počas jedného dlhého súboru (video cez pomalú Wi-Fi > 10 min)
/// nevyhlásila kód za vypršaný a server nevypla uprostred prenosu.
struct Straz<'a> {
    stop: &'a AtomicBool,
    posli: &'a (dyn Fn(UdalostPrenosu) + Send),
    pocty: PoctyFotiek,
    dalsi: Instant,
}

/// Telo žiadosti: najprv bajty, ktoré prišli s hlavičkou, potom spojenie.
struct Telo<'a> {
    zaciatok: &'a [u8],
    r: &'a mut dyn Vstup,
    /// len telo súboru (`/api/subor`); JSON je krátky
    straz: Option<Straz<'a>>,
}

impl Read for Telo<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if let Some(s) = &mut self.straz {
            if s.stop.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "okno prenosu zatvorené"));
            }
            let teraz = Instant::now();
            if teraz >= s.dalsi {
                s.dalsi = teraz + TIK_TELA;
                (s.posli)(UdalostPrenosu::Pocty(s.pocty));
            }
        }
        if !self.zaciatok.is_empty() {
            let n = self.zaciatok.len().min(b.len());
            b[..n].copy_from_slice(&self.zaciatok[..n]);
            self.zaciatok = &self.zaciatok[n..];
            return Ok(n);
        }
        self.r.read(b)
    }
}

/// Stav obsluhy (vlákno servera).
struct Obsluha {
    kod: Kod,
    /// koniec platnosti (kód 10 min, predĺženie činnosťou)
    koniec: Instant,
    zlych: u32,
    pocty: PoctyFotiek,
    /// fotky fotorámiku (zistí sa pri prvej fotke)
    fotiek: Option<usize>,
    miesto: Box<dyn MiestoPrenosu>,
    ns: NastaveniePrenosu,
    posli: Box<dyn Fn(UdalostPrenosu) + Send>,
    stop: Arc<AtomicBool>,
}

/// Voľné miesto po rezerve karty (na stránku).
fn volne_po_rezerve(o: &dyn Otvoreny) -> Json {
    o.volne().map_or(Json::Null, |v| Json::from(v.saturating_sub(crate::album_sukromne::REZERVA_KARTY)))
}

impl Obsluha {
    fn predlz(&mut self) {
        self.koniec = self.koniec.max(Instant::now() + at::PLATNOST_KODU);
    }

    /// Platný kód? Inak odpoveď a či skončiť.
    fn over_kod(&mut self, z: &Ziadost) -> Result<(), (Odpoved, Potom)> {
        if self.stop.load(Ordering::SeqCst) {
            return Err((Odpoved::chyba(410, "vypnute"), Potom::Koniec));
        }
        if Instant::now() >= self.koniec {
            (self.posli)(UdalostPrenosu::Vyprsal);
            return Err((Odpoved::chyba(410, "vyprsal"), Potom::Koniec));
        }
        match z.kod.as_deref() {
            Some(k) if self.kod.sedi(k) => Ok(()),
            Some(k) if k.bytes().any(|b| b.is_ascii_digit()) => {
                self.zlych += 1;
                if self.zlych >= NAJVIAC_ZLYCH_KODOV {
                    (self.posli)(UdalostPrenosu::Zablokovane);
                    return Err((Odpoved::chyba(429, "privela_pokusov"), Potom::Koniec));
                }
                let zostava = NAJVIAC_ZLYCH_KODOV - self.zlych;
                (self.posli)(UdalostPrenosu::ZlyKod(zostava));
                Err((
                    Odpoved::json(
                        401,
                        vec![
                            ("chyba".into(), Json::from("kod")),
                            ("zostava_pokusov".into(), Json::from(zostava)),
                        ],
                    ),
                    Potom::Dalej,
                ))
            }
            _ => Err((Odpoved::chyba(401, "kod"), Potom::Dalej)),
        }
    }

    fn otvor(&mut self) -> Result<Box<dyn Otvoreny>, (Odpoved, Potom)> {
        match self.miesto.otvor() {
            Ok(o) => Ok(o),
            Err(_) => {
                (self.posli)(UdalostPrenosu::Karta);
                Err((Odpoved::chyba(503, "karta"), Potom::Koniec))
            }
        }
    }

    fn citaj_json(&self, r: &mut dyn Vstup, z: &Ziadost) -> Result<Json, Odpoved> {
        let n = z.dlzka.ok_or_else(|| Odpoved::chyba(411, "dlzka"))?;
        if n > NAJVIAC_JSON as u64 {
            return Err(Odpoved::chyba(413, "velke"));
        }
        let mut b = Vec::with_capacity(n as usize);
        Telo { zaciatok: &z.zaciatok_tela[..z.zaciatok_tela.len().min(n as usize)], r, straz: None }
            .take(n)
            .read_to_end(&mut b)
            .map_err(|e| Odpoved::chyba(at::stav_chyby_citania(&e), "ziadost"))?;
        if b.len() as u64 != n {
            return Err(Odpoved::chyba(400, "ziadost"));
        }
        orchidea_media::json::rozober(&b).map_err(|_| Odpoved::chyba(400, "json"))
    }

    fn info(&mut self) -> Result<Odpoved, (Odpoved, Potom)> {
        let o = self.otvor()?;
        let j = self.ns.jazyk;
        let albumy = Druh::VSETKY
            .iter()
            .map(|&d| {
                let koren = o.zaklad().join(d.koren());
                let mut v: Vec<(String, String)> = std::fs::read_dir(&koren)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| {
                        !e.file_name().to_string_lossy().starts_with('.')
                            && std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir())
                    })
                    .map(|e| {
                        (e.file_name().to_string_lossy().into_owned(), albumy::nazov_priecinka(&e.path()))
                    })
                    .collect();
                v.sort();
                let pole = v
                    .into_iter()
                    .map(|(id, nazov)| {
                        Json::Objekt(vec![("id".into(), Json::from(id)), ("nazov".into(), Json::from(nazov))])
                    })
                    .collect();
                (d.kod().to_string(), Json::Pole(pole))
            })
            .collect();
        let predvolene =
            Druh::VSETKY.iter().map(|&d| (d.kod().to_string(), Json::from(d.predvoleny(j)))).collect();
        let limity = vec![
            ("fotky".into(), Json::from(albumy::NAJVIAC_FOTKA)),
            ("hudba".into(), Json::from(albumy::NAJVIAC_SKLADBA)),
            ("videa".into(), Json::from(albumy::NAJVIAC_VIDEO)),
            ("hlbka".into(), Json::from(albumy::NAJVIAC_HLBKA as u64)),
        ];
        Ok(Odpoved::json(
            200,
            vec![
                ("krabicka".into(), Json::from(self.ns.meno.as_str())),
                ("jazyk".into(), Json::from(j.kod())),
                (
                    "plati_s".into(),
                    Json::from(self.koniec.saturating_duration_since(Instant::now()).as_secs()),
                ),
                ("volne".into(), volne_po_rezerve(o.as_ref())),
                ("rezerva".into(), Json::from(crate::album_sukromne::REZERVA_KARTY)),
                ("limity".into(), Json::Objekt(limity)),
                ("predvolene".into(), Json::Objekt(predvolene)),
                ("albumy".into(), Json::Objekt(albumy)),
                ("pocty".into(), self.json_poctov()),
            ],
        ))
    }

    fn json_poctov(&self) -> Json {
        Json::Objekt(vec![
            ("pridanych".into(), Json::from(self.pocty.pridanych)),
            ("bajtov".into(), Json::from(self.pocty.bajtov)),
            ("rovnakych".into(), Json::from(self.pocty.rovnakych)),
            ("odmietnutych".into(), Json::from(self.pocty.odmietnutych)),
        ])
    }

    fn prehlad(&mut self, j: &Json) -> Result<Odpoved, (Odpoved, Potom)> {
        let o = self.otvor()?;
        let album = j.kluc("album").and_then(Json::text).unwrap_or_default();
        let album = album.trim();
        let (mut uz, mut zle) = (Vec::new(), Vec::new());
        for s in j.kluc("subory").map(Json::prvky).unwrap_or_default() {
            let druh =
                s.kluc("druh").and_then(Json::text).and_then(|d| Druh::z_kodu(&d)).filter(|d| d.nahravanie());
            let rel = s.kluc("rel").and_then(Json::text).unwrap_or_default();
            let meno = s.kluc("meno").and_then(Json::text).unwrap_or_default();
            let velkost = s.kluc("velkost").and_then(Json::cele).unwrap_or(0);
            let seg = albumy::segmenty(&rel);
            let povodne = albumy::meno_suboru(&meno).map(|m| m.1);
            let zly = druh.is_none() || seg.is_none() || povodne.is_none() || velkost == 0;
            let je = match (druh, &seg, &povodne) {
                (Some(d), Some(seg), Some(p)) if !zly => {
                    let a = if album.is_empty() { d.predvoleny(self.ns.jazyk) } else { album };
                    albumy::najdi(&o.zaklad().join(d.koren()), a, seg)
                        .is_some_and(|dir| albumy::uz_je(&dir, p, velkost))
                }
                _ => false,
            };
            uz.push(Json::from(je));
            zle.push(Json::from(zly));
        }
        let volne = o.volne().map(|v| v.saturating_sub(crate::album_sukromne::REZERVA_KARTY));
        if let Some(s) = j.kluc("spolu") {
            let c = |k: &str| s.kluc(k).and_then(Json::cele).unwrap_or(0);
            (self.posli)(UdalostPrenosu::Prehlad(PrehladPrenosu {
                suborov: c("suborov"),
                bajtov: c("bajtov"),
                preskocit: c("preskocit"),
                odmietnut: c("odmietnut"),
                volne,
            }));
        } else {
            (self.posli)(UdalostPrenosu::Aktivita);
        }
        Ok(Odpoved::json(
            200,
            vec![
                ("uz_je".into(), Json::Pole(uz)),
                ("zle".into(), Json::Pole(zle)),
                ("volne".into(), volne.map_or(Json::Null, Json::from)),
            ],
        ))
    }

    fn subor(&mut self, r: &mut dyn Vstup, z: &Ziadost) -> (Odpoved, Potom) {
        let Some(dlzka) = z.dlzka else { return (Odpoved::chyba(411, "dlzka"), Potom::Dalej) };
        let album = parameter(&z.cesta, "album").unwrap_or_default();
        let rel = parameter(&z.cesta, "rel").unwrap_or_default();
        let meno = parameter(&z.cesta, "meno").unwrap_or_default();
        let (Some(seg), Some(_)) = (albumy::segmenty(&rel), albumy::meno_suboru(&meno)) else {
            return (Odpoved::chyba(400, "cesta"), Potom::Dalej);
        };
        let album = albumy::ciste_povodne(&album);
        if album.starts_with('.') {
            return (Odpoved::chyba(400, "cesta"), Potom::Dalej);
        }
        let o = match self.otvor() {
            Ok(o) => o,
            Err(x) => return x,
        };
        let fotiek = *self
            .fotiek
            .get_or_insert_with(|| crate::setric_album::zoznam_fotoramiku(o.zaklad()).fotky.len());
        let c = Ciel { album: &album, rel: &seg, jazyk: self.ns.jazyk, volne: o.volne(), fotiek };
        // telo dostane lehotu podľa dĺžky (pomalá Wi-Fi), najviac hodinu
        let navyse = Duration::from_secs(dlzka / NAJMENSIA_RYCHLOST);
        r.lehota_do(Instant::now() + (self.ns.lehota + navyse).min(NAJDLHSIE_TELO));
        let zac = &z.zaciatok_tela[..z.zaciatok_tela.len().min(dlzka as usize)];
        // A Fable D: zatvorené okno preruší aj rozbehnutý súbor; dlhý súbor drží platnosť kódu na TV
        let straz = Straz {
            stop: &self.stop,
            posli: &*self.posli,
            pocty: self.pocty,
            dalsi: Instant::now() + TIK_TELA,
        };
        let mut telo = Telo { zaciatok: zac, r, straz: Some(straz) };
        let vysledok = albumy::prijmi(o.zaklad(), &c, &meno, &mut telo, dlzka);
        let volne = volne_po_rezerve(o.as_ref());
        drop(o);
        match vysledok {
            Ok(p) => {
                match p {
                    Prijatie::Novy(d, b) => {
                        self.pocty.pridanych += 1;
                        self.pocty.bajtov += b;
                        if d == Druh::Fotky {
                            self.fotiek = Some(fotiek + 1);
                        }
                    }
                    Prijatie::Rovnaky(_) => self.pocty.rovnakych += 1,
                }
                self.predlz();
                (self.posli)(UdalostPrenosu::Pocty(self.pocty));
                if !self.ns.pauza.is_zero() {
                    std::thread::sleep(self.ns.pauza);
                }
                let stav = if matches!(p, Prijatie::Novy(..)) { "novy" } else { "rovnaky" };
                (
                    Odpoved::json(
                        200,
                        vec![
                            ("stav".into(), Json::from(stav)),
                            ("druh".into(), Json::from(p.druh().kod())),
                            ("volne".into(), volne),
                        ],
                    ),
                    Potom::Dalej,
                )
            }
            Err(e) => {
                self.pocty.odmietnutych += 1;
                (self.posli)(UdalostPrenosu::Pocty(self.pocty));
                let (stav, kod) = e.http();
                (
                    Odpoved::json(stav, vec![("chyba".into(), Json::from(kod)), ("volne".into(), volne)]),
                    Potom::Dalej,
                )
            }
        }
    }

    fn strom(&mut self, z: &Ziadost) -> Result<Odpoved, (Odpoved, Potom)> {
        let Some(druh) = parameter(&z.cesta, "druh").and_then(|d| Druh::z_kodu(&d)) else {
            return Ok(Odpoved::chyba(400, "druh"));
        };
        let o = self.otvor()?;
        let koren = o.zaklad().join(druh.koren());
        let polozky = albumy::strom(&koren)
            .into_iter()
            .map(|u| {
                Json::Objekt(vec![
                    ("cesta".into(), Json::from(u.cesta)),
                    ("nazov".into(), Json::from(u.nazov)),
                    ("priecinok".into(), Json::from(u.priecinok)),
                    ("hlbka".into(), Json::from(u.hlbka as u64)),
                    ("suborov".into(), Json::from(u.suborov)),
                    ("bajtov".into(), Json::from(u.bajtov)),
                ])
            })
            .collect();
        let skryte = if druh == Druh::Fotky { albumy::skryte_vo_fotoramiku(&koren) } else { Vec::new() };
        (self.posli)(UdalostPrenosu::Aktivita);
        Ok(Odpoved::json(
            200,
            vec![
                ("druh".into(), Json::from(druh.kod())),
                ("polozky".into(), Json::Pole(polozky)),
                ("skryte".into(), Json::Pole(skryte.into_iter().map(Json::from).collect())),
                ("volne".into(), volne_po_rezerve(o.as_ref())),
            ],
        ))
    }

    fn zmaz(&mut self, j: &Json) -> Result<Odpoved, (Odpoved, Potom)> {
        let Some(druh) = j.kluc("druh").and_then(Json::text).and_then(|d| Druh::z_kodu(&d)) else {
            return Ok(Odpoved::chyba(400, "druh"));
        };
        let cesty: Vec<String> =
            j.kluc("cesty").map(Json::prvky).unwrap_or_default().iter().filter_map(|c| c.text()).collect();
        let potvrdit = j.kluc("potvrdit").and_then(Json::logicka).unwrap_or(false);
        let o = self.otvor()?;
        let s = if potvrdit {
            albumy::zmaz(o.zaklad(), druh, &cesty)
        } else {
            albumy::suhrn_mazania(&o.zaklad().join(druh.koren()), &cesty)
        };
        let Some(s) = s else { return Ok(Odpoved::chyba(400, "cesta")) };
        if potvrdit {
            (self.posli)(UdalostPrenosu::Zmazane(s.suborov, s.bajtov));
        }
        self.predlz();
        Ok(Odpoved::json(
            200,
            vec![
                ("zmazane".into(), Json::from(potvrdit)),
                ("priecinkov".into(), Json::from(s.priecinkov)),
                ("suborov".into(), Json::from(s.suborov)),
                ("bajtov".into(), Json::from(s.bajtov)),
                ("nazvy".into(), Json::Pole(s.nazvy.into_iter().map(Json::from).collect())),
                ("volne".into(), volne_po_rezerve(o.as_ref())),
            ],
        ))
    }

    fn fotoramik(&mut self, j: &Json) -> Result<Odpoved, (Odpoved, Potom)> {
        let skryte: Vec<String> =
            j.kluc("skryte").map(Json::prvky).unwrap_or_default().iter().filter_map(|c| c.text()).collect();
        let o = self.otvor()?;
        match albumy::nastav_skryte(&o.zaklad().join(Druh::Fotky.koren()), &skryte) {
            Ok(n) => Ok(Odpoved::json(200, vec![("skrytych".into(), Json::from(n as u64))])),
            Err(_) => Ok(Odpoved::chyba(500, "zapis")),
        }
    }

    /// **Obslúži jednu žiadosť** (bez zásuvky – aj pre skúšky). Poradie: tvar žiadosti → `Host` → pôvod (API) →
    /// kód → telo → úkon.
    fn obsluz(&mut self, r: &mut dyn Vstup, lokalna: Option<IpAddr>) -> (Odpoved, Potom) {
        let z = match citaj_hlavicku(&mut &mut *r) {
            Ok(z) => z,
            Err(stav) => {
                return (Odpoved::chyba(stav, if stav == 408 { "lehota" } else { "ziadost" }), Potom::Dalej);
            }
        };
        match z.host.as_deref() {
            None => return (Odpoved::chyba(400, "hostitel"), Potom::Dalej),
            Some(h) if !hostitel_povoleny(h, lokalna, self.ns.loopback) => {
                return (Odpoved::chyba(421, "hostitel"), Potom::Dalej);
            }
            Some(_) => {}
        }
        let cesta = z.cesta.split('?').next().unwrap_or("").to_string();
        if cesta.starts_with("/api/") && !povod_povoleny(&z) {
            return (Odpoved::chyba(403, "povod"), Potom::Dalej);
        }
        let api = matches!(
            (z.metoda.as_str(), cesta.as_str()),
            ("GET", "/api/info" | "/api/strom")
                | ("POST", "/api/prehlad" | "/api/subor" | "/api/zmaz" | "/api/fotoramik")
        );
        if (z.metoda.as_str(), cesta.as_str()) == ("GET", "/")
            || (z.metoda.as_str(), cesta.as_str()) == ("GET", "/index.html")
        {
            return (
                Odpoved {
                    stav: 200,
                    druh: "text/html; charset=utf-8",
                    telo: stranka(self.ns.jazyk).into_bytes(),
                },
                Potom::Dalej,
            );
        }
        if !api {
            let znama = matches!(
                cesta.as_str(),
                "/" | "/index.html"
                    | "/api/info"
                    | "/api/strom"
                    | "/api/prehlad"
                    | "/api/subor"
                    | "/api/zmaz"
                    | "/api/fotoramik"
            );
            return if znama {
                (Odpoved::chyba(405, "metoda"), Potom::Dalej)
            } else {
                (Odpoved::chyba(404, "cesta"), Potom::Dalej)
            };
        }
        // kód pred telom: bez kódu sa telo súboru nečíta (stránka kód overí skôr – `GET /api/info`)
        if let Err(x) = self.over_kod(&z) {
            return x;
        }
        let vysledok = match (z.metoda.as_str(), cesta.as_str()) {
            ("GET", "/api/info") => {
                self.predlz();
                (self.posli)(UdalostPrenosu::Aktivita);
                self.info()
            }
            ("GET", "/api/strom") => self.strom(&z),
            ("POST", "/api/subor") => return self.subor(r, &z),
            (_, c) => match self.citaj_json(r, &z) {
                Err(o) => Ok(o),
                Ok(j) => match c {
                    "/api/prehlad" => {
                        self.predlz();
                        self.prehlad(&j)
                    }
                    "/api/zmaz" => self.zmaz(&j),
                    _ => self.fotoramik(&j),
                },
            },
        };
        match vysledok {
            Ok(o) => (o, Potom::Dalej),
            Err(x) => x,
        }
    }
}

/// **Spustí server prenosu** (HTTP na prvom voľnom z `ns.porty`) – vlákno s najnižšou prioritou; udalosti pre
/// hostiteľa cez `posli`. Skončí pri zablokovaní, vypršaní (pri ďalšej žiadosti), chybe karty alebo
/// [`ServerPrenosu::zastav`] (okno na TV zatvorené). Spojenia po jednom.
pub fn spusti(
    ns: NastaveniePrenosu,
    kod: Kod,
    miesto: Box<dyn MiestoPrenosu>,
    posli: Box<dyn Fn(UdalostPrenosu) + Send>,
) -> io::Result<ServerPrenosu> {
    let mut chyba = io::Error::new(io::ErrorKind::AddrInUse, "žiadny voľný port");
    let mut listener = None;
    for &p in &ns.porty {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, p)) {
            Ok(l) => {
                listener = Some(l);
                break;
            }
            Err(e) => chyba = e,
        }
    }
    let listener = listener.ok_or(chyba)?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let koniec = Instant::now() + kod.zostava(Instant::now());
    let mut o = Obsluha {
        kod,
        koniec,
        zlych: 0,
        pocty: PoctyFotiek::default(),
        fotiek: None,
        miesto,
        ns,
        posli,
        stop: stop.clone(),
    };
    let stop2 = stop.clone();
    let vlakno = std::thread::Builder::new().name("prenos-siet".into()).spawn(move || {
        let _ = crate::sys::nizka_priorita();
        for spojenie in listener.incoming() {
            if stop2.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut s) = spojenie else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            let _ = s.set_write_timeout(Some(at::LEHOTA_SPOJENIA));
            if !s.peer_addr().is_ok_and(|a| klient_povoleny(a.ip(), o.ns.loopback)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "len_domaca_siet"));
                continue;
            }
            let lokalna = s.local_addr().ok().map(|a| a.ip());
            if o.ns.adresa.is_some_and(|a| lokalna != Some(a)) {
                posli_odpoved(&mut s, &Odpoved::chyba(403, "rozhranie"));
                continue;
            }
            let (odpoved, potom) =
                o.obsluz(&mut SLehotou { s: &s, koniec: Instant::now() + o.ns.lehota }, lokalna);
            posli_odpoved(&mut s, &odpoved);
            if potom == Potom::Koniec {
                break;
            }
        }
        stop2.store(true, Ordering::SeqCst);
    })?;
    Ok(ServerPrenosu { port, stop, zobudene: false, vlakno: Some(vlakno) })
}

// ---------------------------------------------------------------------------------------------------------------
// stránka
// ---------------------------------------------------------------------------------------------------------------

/// Texty stránky: kľúč, čeština, slovenčina, angličtina.
const TEXTY: &[(&str, &str, &str, &str)] = &[
    ("nadpis", "Přenos do krabičky ORCHIDEA", "Prenos do krabičky ORCHIDEA", "Transfer to the ORCHIDEA box"),
    ("kod", "Kód z televizoru (6 číslic)", "Kód z televízora (6 číslic)", "Code from the TV (6 digits)"),
    ("dalej", "Pokračovat", "Pokračovať", "Continue"),
    ("poslat", "Poslat", "Poslať", "Send"),
    ("spravovat", "Spravovat", "Spravovať", "Manage"),
    ("album", "Album (složka)", "Album (priečinok)", "Album (folder)"),
    (
        "album_popis",
        "Prázdné = fotky do „{f}“, hudba do „{h}“, videa do „{v}“. Každý soubor jde podle druhu do FOTKY, HUDBA nebo VIDEA.",
        "Prázdne = fotky do „{f}“, hudba do „{h}“, videá do „{v}“. Každý súbor ide podľa druhu do FOTKY, HUDBA alebo VIDEA.",
        "Empty = photos to “{f}”, music to “{h}”, videos to “{v}”. Each file goes by type to PHOTOS, MUSIC or VIDEOS.",
    ),
    ("vybrat_subory", "Vybrat soubory", "Vybrať súbory", "Choose files"),
    ("vybrat_priecinok", "Vybrat složku", "Vybrať priečinok", "Choose folder"),
    (
        "potiahnut",
        "Nebo sem přetáhněte soubory a složky (i celé struktury s podsložkami).",
        "Alebo sem potiahnite súbory a priečinky (aj celé štruktúry s podpriečinkami).",
        "Or drag files and folders here (whole trees with subfolders too).",
    ),
    ("pocitam", "Počítám velikost…", "Počítam veľkosť…", "Counting size…"),
    (
        "vybrane",
        "Vybráno: {p} složek, {n} souborů, {b}",
        "Vybrané: {p} priečinkov, {n} súborov, {b}",
        "Selected: {p} folders, {n} files, {b}",
    ),
    (
        "rozdelenie",
        "fotky {f} · hudba {h} · videa {v}",
        "fotky {f} · hudba {h} · videá {v}",
        "photos {f} · music {h} · videos {v}",
    ),
    (
        "preskoci",
        "Přeskočí se (už přeneseno): {n}",
        "Preskočí sa (už prenesené): {n}",
        "Skipped (already transferred): {n}",
    ),
    (
        "odmietne",
        "Nepodporovaný formát (nepřenese se): {n}",
        "Nepodporovaný formát (neprenesie sa): {n}",
        "Unsupported format (not transferred): {n}",
    ),
    (
        "previest",
        "Převede se na JPEG (HEIC, WebP…): {n}",
        "Prevedie sa na JPEG (HEIC, WebP…): {n}",
        "Converted to JPEG (HEIC, WebP…): {n}",
    ),
    (
        "volne",
        "Volné na kartě: {b} · Po přenosu zbude: {o}",
        "Voľné na karte: {b} · Po prenose ostane: {o}",
        "Free on the card: {b} · Left after transfer: {o}",
    ),
    (
        "nezmesti",
        "Nevejde se vše – vejde se jen {n} souborů ({b}).",
        "Nezmestí sa všetko – zmestí sa len {n} súborov ({b}).",
        "Not everything fits – only {n} files ({b}) fit.",
    ),
    ("preniest", "Přenést", "Preniesť", "Transfer"),
    (
        "preniest_cast",
        "Přenést jen to, co se vejde",
        "Preniesť len to, čo sa zmestí",
        "Transfer only what fits",
    ),
    ("zrusit", "Zrušit", "Zrušiť", "Cancel"),
    ("zastavit", "Zastavit", "Zastaviť", "Stop"),
    (
        "priebeh",
        "{i} / {n} souborů · {b} z {s}",
        "{i} / {n} súborov · {b} z {s}",
        "{i} / {n} files · {b} of {s}",
    ),
    (
        "hotovo",
        "Hotovo: přeneseno {n} ({b}), už bylo {r}, chyby {c}.",
        "Hotovo: prenesené {n} ({b}), už bolo {r}, chyby {c}.",
        "Done: transferred {n} ({b}), already there {r}, errors {c}.",
    ),
    (
        "zastavene",
        "Zastaveno. Při dalším výběru se přenesené přeskočí.",
        "Zastavené. Pri ďalšom výbere sa prenesené preskočí.",
        "Stopped. Already transferred files are skipped next time.",
    ),
    (
        "obrazovka",
        "Nechte telefon zapnutý, dokud přenos neskončí.",
        "Nechajte telefón zapnutý, kým prenos neskončí.",
        "Keep your phone screen on until the transfer finishes.",
    ),
    ("druh", "Druh", "Druh", "Type"),
    ("fotky", "Fotky", "Fotky", "Photos"),
    ("hudba", "Hudba", "Hudba", "Music"),
    ("videa", "Videa", "Videá", "Videos"),
    ("stiahnute", "Staženo", "Stiahnuté", "Downloads"),
    ("prazdne", "Zatím tu nic není.", "Zatiaľ tu nič nie je.", "Nothing here yet."),
    ("zmazat", "Smazat označené", "Zmazať označené", "Delete selected"),
    ("fotoramik", "ve fotorámečku", "vo fotorámiku", "in photo frame"),
    ("suborov", "{n} souborů · {b}", "{n} súborov · {b}", "{n} files · {b}"),
    (
        "potvrdit",
        "Smazat {co} ({n} souborů, {b})? Nedá se vrátit.",
        "Zmazať {co} ({n} súborov, {b})? Nedá sa vrátiť.",
        "Delete {co} ({n} files, {b})? This cannot be undone.",
    ),
    ("a_dalsie", "a další ({n})", "a ďalšie ({n})", "and more ({n})"),
    ("zmazat_ano", "Smazat", "Zmazať", "Delete"),
    ("zmazane", "Smazáno: {n} souborů ({b}).", "Zmazané: {n} súborov ({b}).", "Deleted: {n} files ({b})."),
    ("ch_kod", "Nesprávný kód.", "Nesprávny kód.", "Wrong code."),
    (
        "ch_vyprsal",
        "Kód vypršel – na televizoru zvolte Nový kód.",
        "Kód vypršal – na televízore zvoľte Nový kód.",
        "The code has expired – choose New code on the TV.",
    ),
    (
        "ch_privela_pokusov",
        "Příliš mnoho pokusů – na televizoru zvolte Nový kód.",
        "Priveľa pokusov – na televízore zvoľte Nový kód.",
        "Too many attempts – choose New code on the TV.",
    ),
    (
        "ch_siet",
        "Krabička neodpovídá. Je okno na televizoru otevřené?",
        "Krabička neodpovedá. Je okno na televízore otvorené?",
        "The box does not respond. Is the window on the TV open?",
    ),
    (
        "ch_vypnute",
        "Okno na televizoru bylo zavřeno.",
        "Okno na televízore bolo zatvorené.",
        "The window on the TV was closed.",
    ),
    (
        "ch_karta",
        "Karta v krabičce se nedá otevřít pro zápis.",
        "Karta v krabičke sa nedá otvoriť na zápis.",
        "The card in the box cannot be opened for writing.",
    ),
    (
        "ch_miesto",
        "Na kartě není dost místa.",
        "Na karte nie je dosť miesta.",
        "Not enough space on the card.",
    ),
    (
        "ch_plny_album",
        "Fotorámeček má už 5000 fotek.",
        "Fotorámik má už 5000 fotiek.",
        "The photo frame already has 5000 photos.",
    ),
    ("ch_typ", "nepodporovaný formát", "nepodporovaný formát", "unsupported format"),
    (
        "ch_heic",
        "HEIC se nepodařilo převést – v iPhonu: Nastavení → Fotoaparát → Formáty → Nejkompatibilnější",
        "HEIC sa nepodarilo previesť – v iPhone: Nastavenia → Fotoaparát → Formáty → Najkompatibilnejšie",
        "HEIC could not be converted – on iPhone: Settings → Camera → Formats → Most Compatible",
    ),
    (
        "ch_vorbis",
        "Ogg Vorbis zatím neumíme přehrát",
        "Ogg Vorbis zatiaľ nevieme prehrať",
        "Ogg Vorbis cannot be played yet",
    ),
    ("ch_velke", "soubor je příliš velký", "súbor je priveľký", "file too large"),
    ("ch_poskodena", "poškozený soubor", "poškodený súbor", "damaged file"),
    (
        "ch_cesta",
        "příliš hluboká složka nebo zlé jméno",
        "priveľmi hlboký priečinok alebo zlé meno",
        "folder too deep or bad name",
    ),
    ("ch_prerusene", "přenos se přerušil", "prenos sa prerušil", "transfer interrupted"),
    ("ch_zapis", "zápis na kartu selhal", "zápis na kartu zlyhal", "writing to the card failed"),
    ("zostava", "Zbývá pokusů: ", "Zostáva pokusov: ", "Attempts left: "),
];

/// Reťazec do JavaScriptu (JSON – bezpečný aj pre `</script>`).
fn js_text(t: &str) -> String {
    Json::from(t).zapis().replace('<', "\\u003c")
}

/// Stránka: vlastné HTML a JS (`prenos_z_telefonu/stranka.html`), texty v jazyku TV vložené ako objekt JSON;
/// údaje zo servera len cez `textContent`.
pub fn stranka(j: Jazyk) -> String {
    let t: Vec<String> = TEXTY
        .iter()
        .map(|(k, cs, sk, en)| {
            let v = match j {
                Jazyk::Cs => cs,
                Jazyk::Sk => sk,
                Jazyk::En => en,
            };
            format!("{}:{}", k, js_text(v))
        })
        .collect();
    include_str!("prenos_z_telefonu/stranka.html")
        .replace("{{LANG}}", j.kod())
        .replace(
            "{{NADPIS}}",
            match j {
                Jazyk::Cs => TEXTY[0].1,
                Jazyk::Sk => TEXTY[0].2,
                Jazyk::En => TEXTY[0].3,
            },
        )
        .replace("{{T}}", &format!("{{{}}}", t.join(",")))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// **A Fable D (bezpečnosť):** telo súboru – zatvorené okno (`stop`) čítanie preruší chybou (súbor nedobieha po
    /// zatvorení okna); dlhé telo raz za [`TIK_TELA`] ohlási súčty (TV nevyhlási kód za vypršaný uprostred súboru);
    /// telo bez stráže (JSON) sa číta ako doteraz.
    #[test]
    fn fable_d_telo_stop_a_tik() {
        use std::sync::atomic::AtomicU32;
        let stop = AtomicBool::new(false);
        let tikov = AtomicU32::new(0);
        let posli = |u: UdalostPrenosu| {
            assert!(matches!(u, UdalostPrenosu::Pocty(_)));
            tikov.fetch_add(1, Ordering::SeqCst);
        };
        let mut zdroj = io::Cursor::new(vec![7u8; 64]);
        let straz =
            Straz { stop: &stop, posli: &posli, pocty: PoctyFotiek::default(), dalsi: Instant::now() };
        let mut t = Telo { zaciatok: &[1, 2], r: &mut zdroj, straz: Some(straz) };
        let mut b = [0u8; 8];
        assert_eq!(t.read(&mut b).unwrap(), 2, "najprv bajty z hlavičky");
        assert_eq!(tikov.load(Ordering::SeqCst), 1, "čas tiku prešiel – súčty hostiteľovi");
        assert_eq!(t.read(&mut b).unwrap(), 8);
        assert_eq!(tikov.load(Ordering::SeqCst), 1, "ďalší tik až o TIK_TELA");
        stop.store(true, Ordering::SeqCst);
        assert_eq!(t.read(&mut b).unwrap_err().kind(), io::ErrorKind::ConnectionAborted);
        // prerušené telo = odmietnutie Prerusene (dočasný súbor zmaže `albumy::prijmi`)
        let mut zdroj = io::Cursor::new(vec![7u8; 64]);
        let mut bez = Telo { zaciatok: &[], r: &mut zdroj, straz: None };
        assert_eq!(bez.read(&mut b).unwrap(), 8, "bez stráže ako doteraz");
    }
    use crate::albumy::skusky::{flac, jpeg, priecinok_skusky};
    use std::sync::Mutex;

    type Udalosti = Arc<Mutex<Vec<UdalostPrenosu>>>;

    fn server(zaklad: &Path, volne: Option<u64>, kod: &str) -> (ServerPrenosu, Udalosti) {
        let ns = NastaveniePrenosu {
            porty: vec![0],
            meno: "ORCHIDEA 01".into(),
            jazyk: Jazyk::Sk,
            lehota: Duration::from_secs(5),
            loopback: true,
            adresa: None,
            pauza: Duration::ZERO,
        };
        let u: Udalosti = Arc::default();
        let u2 = u.clone();
        let s = spusti(
            ns,
            Kod::pevny(kod, at::PLATNOST_KODU),
            Box::new(PriecinokPrenosu { cesta: zaklad.to_path_buf(), volne }),
            Box::new(move |x| u2.lock().unwrap().push(x)),
        )
        .unwrap();
        (s, u)
    }

    /// Jedna žiadosť cez TCP → (stav, telo).
    fn ziadost(port: u16, metoda: &str, cesta: &str, kod: Option<&str>, telo: &[u8]) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut h = format!(
            "{metoda} {cesta} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n",
            telo.len()
        );
        if let Some(k) = kod {
            h.push_str(&format!("X-Orchidea-Kod: {k}\r\n"));
        }
        h.push_str("\r\n");
        s.write_all(h.as_bytes()).unwrap();
        let _ = s.write_all(telo);
        let mut o = Vec::new();
        let _ = s.read_to_end(&mut o);
        let o = String::from_utf8_lossy(&o).into_owned();
        let stav = o.get(9..12).and_then(|x| x.parse().ok()).unwrap_or(0);
        let telo = o.split_once("\r\n\r\n").map(|x| x.1.to_string()).unwrap_or_default();
        (stav, telo)
    }

    fn enc(t: &str) -> String {
        t.bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect()
    }

    #[test]
    fn h429_url_a_parametre() {
        assert_eq!(dekoduj_url("Moje%20najlep%C5%A1ie").as_deref(), Some("Moje najlepšie"));
        assert_eq!(dekoduj_url("a+b").as_deref(), Some("a b"));
        assert_eq!(dekoduj_url("%zz"), None);
        assert_eq!(dekoduj_url("%C5"), None, "neplatné UTF-8");
        assert_eq!(parameter("/api/subor?album=A%2FB&meno=x.jpg", "album").as_deref(), Some("A/B"));
        assert_eq!(parameter("/api/subor?meno=x", "rel"), None);
    }

    /// Zdroj spojenia: verejné adresy (aj zdieľaný priestor poskytovateľa 100.64/10, IPv4 v IPv6) odmietnuté.
    #[test]
    fn h429_len_domaca_siet() {
        for ok in [
            "192.168.1.5",
            "10.0.0.2",
            "172.16.4.4",
            "169.254.1.1",
            "fe80::1",
            "fd00::5",
            "::ffff:192.168.0.9",
        ] {
            assert!(klient_povoleny(ok.parse().unwrap(), false), "{ok}");
        }
        for zle in
            ["8.8.8.8", "100.64.0.1", "1.1.1.1", "2001:4860::8888", "::ffff:8.8.8.8", "127.0.0.1", "::1"]
        {
            assert!(!klient_povoleny(zle.parse().unwrap(), false), "{zle}");
        }
    }

    /// **Celý prenos cez TCP:** stránka bez kódu, API s kódom; fotka, skladba (podľa obsahu do FOTKY a HUDBA),
    /// rovnaká, zlý typ, zlý kód (počítaný), cudzí pôvod, prehľad (preskočenie prenesených), strom, mazanie
    /// s potvrdením, plná karta.
    #[cfg_attr(target_family = "wasm", ignore = "sieť")]
    #[test]
    fn h429_server_prijatie_odmietnutia_a_mazanie() {
        let z = priecinok_skusky("server");
        let (s, u) = server(&z, None, "123456");
        let p = s.port();
        let (st, html) = ziadost(p, "GET", "/", None, b"");
        assert_eq!(st, 200);
        assert!(html.contains("<html lang=\"sk\"") && html.contains("Prenos do krabičky"));
        assert_eq!(ziadost(p, "GET", "/api/info", None, b"").0, 401, "bez kódu");
        let (st, info) = ziadost(p, "GET", "/api/info", Some("123 456"), b"");
        assert_eq!(st, 200, "{info}");
        assert!(info.contains("\"predvolene\"") && info.contains("Z telefónu"));
        // fotka a skladba do toho istého albumu – každá do svojho systémového priečinka
        let j = jpeg(7);
        let cesta = format!(
            "/api/subor?album={}&rel={}&meno={}",
            enc("Vianoce 2026"),
            enc("Deň 1"),
            enc("IMG 1.jpg")
        );
        let (st, t) = ziadost(p, "POST", &cesta, Some("123456"), &j);
        assert_eq!(st, 200, "{t}");
        assert!(t.contains("\"novy\"") && t.contains("\"fotky\""));
        assert_eq!(std::fs::read(z.join("ORCHIDEA/FOTKY/vianoce_2026/den_1/img_1.jpg")).unwrap(), j);
        let f = flac("Tichá noc");
        let cesta_f = format!("/api/subor?album={}&meno={}", enc("Vianoce 2026"), enc("Tichá noc.flac"));
        assert_eq!(ziadost(p, "POST", &cesta_f, Some("123456"), &f).0, 200);
        assert!(z.join("ORCHIDEA/HUDBA/vianoce_2026/ticha_noc.flac").is_file());
        // rovnaká, zlý typ, cesta s .. – odmietnuté, nič na disku
        let (_, t) = ziadost(p, "POST", &cesta, Some("123456"), &j);
        assert!(t.contains("\"rovnaky\""), "{t}");
        let (st, t) = ziadost(p, "POST", "/api/subor?meno=a.jpg", Some("123456"), b"%PDF-1.7 nie je fotka");
        assert_eq!(st, 415, "{t}");
        assert_eq!(ziadost(p, "POST", "/api/subor?rel=..%2Fx&meno=a.jpg", Some("123456"), &j).0, 400);
        // prehľad: prenesená fotka sa preskočí, iná veľkosť nie, zlá cesta označená
        let telo = format!(
            r#"{{"album":"Vianoce 2026","subory":[{{"rel":"Deň 1","meno":"IMG 1.jpg","velkost":{n},"druh":"fotky"}},{{"rel":"Deň 1","meno":"IMG 1.jpg","velkost":5,"druh":"fotky"}},{{"rel":"../x","meno":"a.jpg","velkost":5,"druh":"fotky"}}],"spolu":{{"suborov":3,"bajtov":100,"preskocit":1,"odmietnut":1}}}}"#,
            n = j.len()
        );
        let (st, t) = ziadost(p, "POST", "/api/prehlad", Some("123456"), telo.as_bytes());
        assert_eq!(st, 200, "{t}");
        assert!(
            t.contains("\"uz_je\":[true,false,false]") && t.contains("\"zle\":[false,false,true]"),
            "{t}"
        );
        // strom a mazanie s potvrdením
        let (_, t) = ziadost(p, "GET", "/api/strom?druh=fotky", Some("123456"), b"");
        assert!(t.contains("Vianoce 2026") && t.contains("IMG 1.jpg"), "{t}");
        let zm = br#"{"druh":"fotky","cesty":["vianoce_2026"]}"#;
        let (_, t) = ziadost(p, "POST", "/api/zmaz", Some("123456"), zm);
        assert!(t.contains("\"zmazane\":false") && t.contains("\"suborov\":1"), "{t}");
        assert!(z.join("ORCHIDEA/FOTKY/vianoce_2026").is_dir(), "bez potvrdenia nič");
        assert_eq!(
            ziadost(
                p,
                "POST",
                "/api/zmaz",
                Some("123456"),
                br#"{"druh":"fotky","cesty":["../HUDBA"],"potvrdit":true}"#
            )
            .0,
            400
        );
        let (_, t) = ziadost(
            p,
            "POST",
            "/api/zmaz",
            Some("123456"),
            br#"{"druh":"fotky","cesty":["vianoce_2026"],"potvrdit":true}"#,
        );
        assert!(t.contains("\"zmazane\":true"), "{t}");
        assert!(!z.join("ORCHIDEA/FOTKY/vianoce_2026").exists());
        assert!(z.join("ORCHIDEA/HUDBA/vianoce_2026/ticha_noc.flac").is_file(), "hudba ostala");
        // zlý kód sa počíta; po 5 koniec
        for _ in 0..4 {
            assert_eq!(ziadost(p, "GET", "/api/info", Some("000000"), b"").0, 401);
        }
        assert_eq!(ziadost(p, "GET", "/api/info", Some("000000"), b"").0, 429);
        s.zastav_a_pockaj();
        let u = u.lock().unwrap();
        assert!(u.contains(&UdalostPrenosu::ZlyKod(4)) && u.contains(&UdalostPrenosu::Zablokovane));
        assert!(
            u.iter().any(|x| matches!(x, UdalostPrenosu::Prehlad(p) if p.suborov == 3 && p.preskocit == 1))
        );
        assert!(
            u.iter().any(|x| matches!(x, UdalostPrenosu::Pocty(p) if p.pridanych == 2 && p.rovnakych == 1))
        );
        assert!(u.contains(&UdalostPrenosu::Zmazane(1, j.len() as u64)));
        let _ = std::fs::remove_dir_all(&z);
    }

    /// Plná karta (voľné pod rezervou) – 507 pred čítaním tela; cudzí pôvod a hostiteľ odmietnutí.
    #[cfg_attr(target_family = "wasm", ignore = "sieť")]
    #[test]
    fn h429_plna_karta_a_cudzi_povod() {
        let z = priecinok_skusky("plna");
        let (s, _) = server(&z, Some(100 << 20), "654321");
        let p = s.port();
        let j = jpeg(3);
        let (st, t) = ziadost(p, "POST", "/api/subor?meno=a.jpg", Some("654321"), &j);
        assert_eq!(st, 507, "{t}");
        assert!(t.contains("\"miesto\""));
        assert!(!z.join("ORCHIDEA/FOTKY").exists() || albumy::strom(&z.join("ORCHIDEA/FOTKY")).is_empty());
        // cudzí pôvod (CSRF) a meno hostiteľa (DNS rebinding)
        let mut c = TcpStream::connect(("127.0.0.1", p)).unwrap();
        c.write_all(format!("GET /api/info HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nOrigin: http://zly.example\r\nX-Orchidea-Kod: 654321\r\n\r\n").as_bytes()).unwrap();
        let mut o = String::new();
        let _ = c.read_to_string(&mut o);
        assert!(o.starts_with("HTTP/1.1 403"), "{o}");
        let mut c = TcpStream::connect(("127.0.0.1", p)).unwrap();
        c.write_all(b"GET / HTTP/1.1\r\nHost: zly.example\r\n\r\n").unwrap();
        let mut o = String::new();
        let _ = c.read_to_string(&mut o);
        assert!(o.starts_with("HTTP/1.1 421"), "{o}");
        s.zastav_a_pockaj();
        let _ = std::fs::remove_dir_all(&z);
    }

    /// Vypršaný kód: žiadosť dostane 410 a server skončí.
    #[test]
    fn h429_vyprsany_kod() {
        let z = priecinok_skusky("vyprsal");
        let mut o = Obsluha {
            kod: Kod::pevny("111111", Duration::ZERO),
            koniec: Instant::now(),
            zlych: 0,
            pocty: PoctyFotiek::default(),
            fotiek: None,
            miesto: Box::new(PriecinokPrenosu { cesta: z.clone(), volne: None }),
            ns: NastaveniePrenosu {
                loopback: true,
                ..NastaveniePrenosu::prevadzka("x".into(), Jazyk::Cs, IpAddr::V4(Ipv4Addr::LOCALHOST))
            },
            posli: Box::new(|_| {}),
            stop: Arc::default(),
        };
        let mut r = io::Cursor::new(
            b"GET /api/info HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Orchidea-Kod: 111111\r\n\r\n".to_vec(),
        );
        let (od, potom) = o.obsluz(&mut r, None);
        assert_eq!((od.stav, potom), (410, Potom::Koniec));
        let _ = std::fs::remove_dir_all(&z);
    }

    #[test]
    fn h429_stranka_v_troch_jazykoch() {
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            let s = stranka(j);
            assert!(!s.contains("{{"), "nevyplnené miesto");
            assert!(s.contains(&format!("lang=\"{}\"", j.kod())));
            assert!(!s.contains("http://") && !s.contains("https://"), "žiadne cudzie zdroje");
        }
    }
}
