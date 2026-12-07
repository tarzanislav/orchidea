//! Klient služby sledovania pozretého: odoslanie požiadaviek ([`crate::ziadosti`]) s osobným tokenom, šetrné
//! opakovanie a rozbor odpovedí ([`crate::typy`]). Sieť je za rozhraním [`Prenos`] – na krabičke a počítači
//! [`PrenosSiete`] (vlastné HTTP/1.1 a TLS 1.3 z `orchidea-siet`), v skúškach čokoľvek iné.
//!
//! **H59 – trvalé spojenia:** [`PrenosSiete`] ide cez bazén spojení procesu (`orchidea_siet::bazen`, RFC 9112
//! 9.3): GET (zoznamy, strany, stav) na znovu použitom spojení bez novej výmeny TLS; POST, PUT a DELETE vždy na
//! novom spojení, takže `odoslane: false` ostáva pravdivé (hlásenie prehrávania sa po zlyhaní pred odoslaním
//! smie zopakovať). Spojenie sa vráti po celom prečítanom tele; krátke telo (do 64 KiB) sa prečíta hneď, aj keď
//! ho klient nepotrebuje.

use std::io::Read;
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use orchidea_media::json::Json;
use orchidea_siet::bazen::{self, Bazen};
use orchidea_siet::http::{self, Hlavicka, Metoda, Url};
use orchidea_siet::tls::Overovac;

use crate::chyba::Chyba;
use crate::typy::{
    Akcia, Ciel, DetailSerialu, DetailZoznamu, DruhMedia, Hodnotenie, Identifikatory, NovyToken,
    OdpovedScrobble, Polozka, Pouzivatel, Problem, Statistiky, StavTitulu, StavZaradenia, Tajomstvo,
    TokenRozhrania, VysledokSync, Zaner, Zoznam, bez_tajomstiev, prvky_zoznamu, rozober_detail_serialu,
    rozober_detail_zoznamu, rozober_jednu, rozober_json, rozober_novy_token, rozober_polozky,
    rozober_pouzivatela, rozober_problem, rozober_scrobble, rozober_statistiky, rozober_stav,
    rozober_stav_zaradenia, rozober_sync, rozober_token_rozhrania, rozober_zanre, rozober_zoznam,
};
use crate::ziadosti::{
    self, DruhKatalogu, ExterneId, FilterKatalogu, HromadnePozrete, JSON, Objav, Opakovanie, PRIJIMA_JSON,
    PolozkaZoznamu, Rozpozerane, STROP_HISTORIE, STROP_POLOZIEK_ZOZNAMU, Strana, Strop, UdajeZoznamu,
    VnutornyCiel, VnutornyTitul, Zbierka, Ziadost,
};

/// Predpona ciest rozhrania.
pub const PREDPONA: &str = "/api/v1";
/// Najväčšie telo odpovede JSON (história a zoznamy s `extended=full` majú stovky kB).
pub const NAJVIAC_BAJTOV_JSON: usize = 8 << 20;
/// Najväčšie čítané telo chybovej odpovede.
const NAJVIAC_BAJTOV_CHYBY: usize = 64 << 10;
/// H59: najväčšie telo odpovede, ktoré sa prečíta hneď do pamäte (spojenie ostane v bazéne, aj keď ho klient
/// nečíta); dlhšie ide prúdom.
const KRATKE_TELO: u64 = 64 << 10;
/// Prvý odstup po 429 bez `Retry-After` (potom dvojnásobok).
const PRVY_ODKLAD: Duration = Duration::from_secs(2);
/// Najdlhší odstup bez `Retry-After`.
const NAJDLHSI_ODKLAD: Duration = Duration::from_secs(60);
/// Najdlhší odstup podľa `Retry-After` (dlhší sa obmedzí).
const NAJDLHSI_RETRY_AFTER: Duration = Duration::from_secs(3600);
/// Odstup pred jediným zopakovaním po chybe siete.
const ODSTUP_PO_SIETI: Duration = Duration::from_secs(1);
/// Najviac položiek v jednej dávke hromadného označenia **\[H\]** (strop služby neuvádza).
pub const NAJVIAC_V_DAVKE: usize = 100;

/// Odpoveď služby: hlavička a telo na čítanie prúdom.
pub struct Odpoved {
    pub hlavicka: Hlavicka,
    pub telo: Box<dyn Read + Send>,
}

impl std::fmt::Debug for Odpoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Odpoved({} {})", self.hlavicka.stav, self.hlavicka.dovod)
    }
}

impl Odpoved {
    /// Stavový kód HTTP.
    pub fn stav(&self) -> u16 {
        self.hlavicka.stav
    }

    /// Úspech (2xx).
    pub fn uspech(&self) -> bool {
        (200..300).contains(&self.hlavicka.stav)
    }

    /// Celé telo, najviac `najviac` bajtov (viac je chyba – ochrana pamäte krabičky).
    pub fn cele(&mut self, najviac: usize) -> Result<Vec<u8>, Chyba> {
        let mut v = Vec::new();
        (&mut self.telo)
            .take(najviac as u64 + 1)
            .read_to_end(&mut v)
            .map_err(|e| Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true })?;
        if v.len() > najviac {
            return Err(Chyba::Odpoved(format!("telo odpovede je väčšie ako {najviac} B")));
        }
        Ok(v)
    }

    /// Popis chyby z tela a pole `Retry-After`; telo sa číta najviac do 64 KiB.
    fn problem(mut self) -> Box<Problem> {
        let stav = self.stav();
        let teraz = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let opakovat_po_s = self.hlavicka.pole("retry-after").and_then(|t| rozober_retry_after(t, teraz));
        let telo = self.cele(NAJVIAC_BAJTOV_CHYBY).unwrap_or_default();
        Box::new(Problem { opakovat_po_s, ..rozober_problem(stav, &telo) })
    }
}

/// Dni od 1. 1. 1970 pre dátum gregoriánskeho kalendára (algoritmus „days from civil“).
fn dni_od_1970(rok: i64, mesiac: i64, den: i64) -> i64 {
    let r = if mesiac <= 2 { rok - 1 } else { rok };
    let era = r.div_euclid(400);
    let roku_ery = r - era * 400;
    let den_roka = (153 * (mesiac + if mesiac > 2 { -3 } else { 9 }) + 2) / 5 + den - 1;
    let den_ery = roku_ery * 365 + roku_ery / 4 - roku_ery / 100 + den_roka;
    era * 146_097 + den_ery - 719_468
}

/// Hodnota poľa `Retry-After` v sekundách od `teraz_s` (RFC 9110 10.2.3): `delay-seconds` alebo dátum
/// `IMF-fixdate` (`Sun, 06 Nov 1994 08:49:37 GMT`, 5.6.7); dátum v minulosti = 0; iné tvary → `None`.
pub fn rozober_retry_after(t: &str, teraz_s: u64) -> Option<u64> {
    let t = t.trim();
    if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
        return Some(t.parse().unwrap_or(u64::MAX));
    }
    let (_, zvysok) = t.split_once(", ")?;
    let c: Vec<&str> = zvysok.split(' ').collect();
    let [den, mesiac, rok, cas, "GMT"] = c.as_slice() else { return None };
    const MESIACE: [&str; 12] =
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mesiac = MESIACE.iter().position(|m| m == mesiac)? as i64 + 1;
    let cisla = |s: &str, n: usize| {
        (s.len() == n && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i64>().ok())?
    };
    let (den, rok) = (cisla(den, 2)?, cisla(rok, 4)?);
    let h: Vec<i64> = cas.split(':').map(|x| cisla(x, 2)).collect::<Option<_>>()?;
    let [hod, min, sek] = h.as_slice() else { return None };
    if !(1..=31).contains(&den) || *hod > 23 || *min > 59 || *sek > 60 {
        return None;
    }
    let kedy = dni_od_1970(rok, mesiac, den) * 86_400 + hod * 3600 + min * 60 + sek;
    Some((kedy - teraz_s as i64).max(0) as u64)
}

/// Odoslanie jednej požiadavky.
pub trait Prenos {
    /// Pošle požiadavku a vráti odpoveď (aj chybový stav – rozhodne klient). Chyba siete musí byť
    /// [`Chyba::Siet`] s pravdivým `odoslane`: `false` len vtedy, keď z požiadavky isto nič neodišlo.
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba>;

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania – len čísla; prenos bez bazéna
    /// (skúšky) `(0, 0)`.
    fn spojenia(&mut self) -> (usize, usize) {
        (0, 0)
    }
}

/// Preklad mena na adresy.
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// Prenos cez sieť: vlastné HTTP/1.1 (`orchidea_siet::http`) a pri `https://` TLS 1.3 s overením servera.
/// H59: spojenia z bazéna procesu (`orchidea_siet::bazen::spolocny`) – preklad a výmena TLS len pri novom.
pub struct PrenosSiete {
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní
    pub necinnost: Duration,
    overenie: Option<Box<dyn Overovac + Send + Sync>>,
    preloz: Prekladac,
    /// H59: bazén trvalých spojení (predvolený spoločný bazén procesu)
    bazen: &'static Bazen,
    /// H59: odpovede na (novom, znovu použitom) spojení od posledného [`Prenos::spojenia`]
    spojenia: (usize, usize),
}

impl std::fmt::Debug for PrenosSiete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "PrenosSiete(spojenie {:?}, nečinnosť {:?}, overenie {})",
            self.cakanie,
            self.necinnost,
            self.overenie.is_some()
        )
    }
}

impl PrenosSiete {
    /// `overenie` – overenie servera pre `https://` (napr. `orchidea_siet::x509::Overenie::mozilla` s časom zo
    /// siete); `None` = len `http://` (`https://` skončí chybou, nikdy sa nepošle bez overenia).
    pub fn novy(overenie: Option<Box<dyn Overovac + Send + Sync>>) -> PrenosSiete {
        PrenosSiete {
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(20),
            overenie,
            preloz: Box::new(|m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie)),
            bazen: bazen::spolocny(),
            spojenia: (0, 0),
        }
    }

    /// Iný prekladač mien (napr. vlastné DNS správcu systému).
    pub fn s_prekladom(mut self, preloz: Prekladac) -> PrenosSiete {
        self.preloz = preloz;
        self
    }

    /// H59: iný bazén spojení (skúšky – vlastné počty; `Bazen::novy(0, 0, …)` = vždy nové spojenie).
    pub fn s_bazenom(self, bazen: &'static Bazen) -> PrenosSiete {
        PrenosSiete { bazen, ..self }
    }

    /// Nové overenie servera (napr. s novým časom zo siete).
    pub fn nastav_overenie(&mut self, overenie: Option<Box<dyn Overovac + Send + Sync>>) {
        self.overenie = overenie;
    }
}

impl Prenos for PrenosSiete {
    fn posli(
        &mut self,
        metoda: Metoda,
        url: &Url,
        polia: &[(&str, &str)],
        telo: Option<&[u8]>,
    ) -> Result<Odpoved, Chyba> {
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        // H59: z bazéna (GET znovu použité spojenie, ostatné metódy nové); kým sa spojenie nenadviaže, z požiadavky
        // nič neodišlo – bazén to povie v `odoslane`
        let o = bazen::ziadaj(self.bazen, metoda, url, polia, telo, &mut *self.preloz, &n)
            .map_err(|z| Chyba::Siet { chyba: z.chyba, odoslane: z.odoslane })?;
        if o.znova {
            self.spojenia.1 += 1;
        } else {
            self.spojenia.0 += 1;
        }
        // krátke telo hneď do pamäte – spojenie sa vráti, aj keď klient odpoveď (stav služby, zmena) nečíta
        let telo = o
            .telo
            .kratke_do_pamate(KRATKE_TELO)
            .map_err(|e| Chyba::Siet { chyba: http::Chyba::Spojenie(e), odoslane: true })?;
        Ok(Odpoved { hlavicka: o.hlavicka, telo })
    }

    fn spojenia(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.spojenia)
    }
}

/// Všetky strany zoznamu: strany po `velkost` (už obmedzenej na strop koncového bodu), koniec pri kratšej
/// alebo prázdnej strane, pri dlhšej strane (služba `limit` nevzala do úvahy) a po `najviac` položkách.
pub fn vsetky_strany<T>(
    velkost: u32,
    najviac: usize,
    uplne: bool,
    mut strana: impl FnMut(&Strana) -> Result<Vec<T>, Chyba>,
) -> Result<Vec<T>, Chyba> {
    let velkost = velkost.max(1);
    let mut vsetko = Vec::new();
    let mut offset = 0u32;
    loop {
        let s = Strana { limit: Some(velkost), offset, uplne };
        let v = strana(&s)?;
        let n = v.len();
        vsetko.extend(v);
        if n == 0 || n != velkost as usize || vsetko.len() >= najviac {
            vsetko.truncate(najviac);
            return Ok(vsetko);
        }
        offset = offset.saturating_add(n as u32);
    }
}

/// Klient služby sledovania pozretého (rozhranie podobné Trakt).
///
/// **Adresu služby a osobný token dáva volajúci** (nastavenia krabičky; token prenesie zberač z PC) – nič nie je
/// napísané v kóde. `Debug` nevypíše adresu ani token; token ide len v poli `Authorization: Bearer`.
///
/// **Šetrne:** jedna požiadavka naraz (`&mut self`; H59 spojenie z bazéna procesu); na 429 klient počká podľa
/// `Retry-After` (alebo 2 s, 4 s, 8 s …) a skúsi znova najviac [`Klient::najviac_opakovani`]-krát; dlhší odstup
/// ako [`Klient::najdlhsie_cakanie`] nečaká – vráti chybu a do uplynutia odstupu nič neposiela
/// ([`Chyba::Odlozene`]). Po chybe siete zopakuje raz len čítanie a idempotentné zmeny; prehrávanie (scrobble)
/// s rovnakým telom len vtedy, keď spojenie zlyhalo ešte pred odoslaním; ostatné zmeny nikdy.
pub struct Klient {
    zaklad: Url,
    /// predpona rozhrania (predvolená [`PREDPONA`])
    pub predpona: String,
    token: Option<Tajomstvo>,
    /// jazyk textov (`lang`, aj BCP 47 – napr. `sk`, `cs-CZ`); `None` = originál
    pub jazyk: Option<String>,
    /// najväčšie telo odpovede JSON
    pub najviac_bajtov: usize,
    /// najviac opakovaní po 429 v jednom volaní
    pub najviac_opakovani: u32,
    /// najdlhší odstup, na ktorý klient v jednom volaní počká
    pub najdlhsie_cakanie: Duration,
    /// najviac položiek v dávke hromadného označenia
    pub davka: usize,
    prenos: Box<dyn Prenos + Send>,
    spanok: Box<dyn FnMut(Duration) + Send>,
    /// nič neposielať skôr ako (služba žiadala odstup)
    nie_skor: Option<Instant>,
    dalsi_odklad: Duration,
}

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Klient sledovania (adresa …, token {}, jazyk {:?})",
            if self.token.is_some() { "…" } else { "-" },
            self.jazyk
        )
    }
}

/// Telo úspešnej odpovede ako JSON bez tajných textov (zmeny, kde tvar odpovede nie je známy).
fn surovy(j: Json) -> Json {
    bez_tajomstiev(&j)
}

fn neprazdne(id: &str) -> Result<(), Chyba> {
    if id.trim().is_empty() { Err(Chyba::Vstup("prázdny identifikátor")) } else { Ok(()) }
}

fn s_identifikatormi(c: &Ciel) -> Result<(), Chyba> {
    if c.identifikatory().prazdne() { Err(Chyba::Vstup("cieľ bez identifikátora")) } else { Ok(()) }
}

impl Klient {
    /// Klient služby so základnou adresou `zaklad` (`https://meno[:port]` alebo s cestou, bez otázky) a osobným
    /// tokenom (`None` = len `/health`; token sa dá zadať neskôr – [`Klient::nastav_token`]).
    pub fn novy(zaklad: &str, token: Option<&str>, prenos: Box<dyn Prenos + Send>) -> Result<Klient, Chyba> {
        let mut u = Url::rozober(zaklad).map_err(|_| Chyba::Adresa("neplatná adresa služby"))?;
        if u.cesta.contains('?') {
            return Err(Chyba::Adresa("adresa služby nesmie mať otázku (?)"));
        }
        while u.cesta.ends_with('/') {
            u.cesta.pop();
        }
        let token = token.map(|t| Tajomstvo::nove(t).ok_or(Chyba::Token)).transpose()?;
        Ok(Klient {
            zaklad: u,
            predpona: PREDPONA.to_string(),
            token,
            jazyk: None,
            najviac_bajtov: NAJVIAC_BAJTOV_JSON,
            najviac_opakovani: 3,
            najdlhsie_cakanie: Duration::from_secs(60),
            davka: NAJVIAC_V_DAVKE,
            prenos,
            spanok: Box::new(std::thread::sleep),
            nie_skor: None,
            dalsi_odklad: PRVY_ODKLAD,
        })
    }

    /// Klient cez sieť ([`PrenosSiete`]).
    pub fn cez_siet(
        zaklad: &str,
        token: Option<&str>,
        overenie: Option<Box<dyn Overovac + Send + Sync>>,
    ) -> Result<Klient, Chyba> {
        Klient::novy(zaklad, token, Box::new(PrenosSiete::novy(overenie)))
    }

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania ([`Prenos::spojenia`]).
    pub fn spojenia(&mut self) -> (usize, usize) {
        self.prenos.spojenia()
    }

    /// Iné čakanie pri odstupe (skúšky – bez skutočného spánku; hostiteľ – prerušiteľné čakanie).
    pub fn s_cakanim(mut self, spanok: Box<dyn FnMut(Duration) + Send>) -> Klient {
        self.spanok = spanok;
        self
    }

    /// Nový osobný token (`None` = zabudnúť); neplatný → [`Chyba::Token`], starý ostane.
    pub fn nastav_token(&mut self, token: Option<&str>) -> Result<(), Chyba> {
        self.token = token.map(|t| Tajomstvo::nove(t).ok_or(Chyba::Token)).transpose()?;
        Ok(())
    }

    /// Klient má token.
    pub fn ma_token(&self) -> bool {
        self.token.is_some()
    }

    // ------------------------------------------------------------------------------------ odoslanie

    fn url(&self, z: &Ziadost) -> Result<Url, Chyba> {
        let predpona = if z.koren { "" } else { self.predpona.as_str() };
        self.zaklad
            .spoj(&format!("{}{predpona}{}", self.zaklad.cesta, z.cesta))
            .map_err(|_| Chyba::Adresa("neplatná cesta rozhrania"))
    }

    fn posli(&mut self, z: &Ziadost) -> Result<Odpoved, Chyba> {
        let url = self.url(z)?;
        let bearer = if z.koren {
            None
        } else {
            Some(format!("Bearer {}", self.token.as_ref().ok_or(Chyba::Token)?.odhal()))
        };
        let mut polia: Vec<(&str, &str)> = vec![("Accept", PRIJIMA_JSON)];
        if z.telo.is_some() {
            polia.push(("Content-Type", JSON));
        }
        if let Some(b) = &bearer {
            polia.push(("Authorization", b));
        }
        self.prenos.posli(z.metoda, &url, &polia, z.telo.as_deref().map(str::as_bytes))
    }

    /// Požiadavka so šetrným opakovaním (pozri [`Klient`]).
    fn vykonaj(&mut self, z: &Ziadost) -> Result<Odpoved, Chyba> {
        if let Some(kedy) = self.nie_skor {
            let teraz = Instant::now();
            if teraz < kedy {
                return Err(Chyba::Odlozene(kedy - teraz));
            }
            self.nie_skor = None;
        }
        let mut po_429 = 0;
        let mut po_sieti = false;
        loop {
            match self.posli(z) {
                // 429 (RFC 6585 4) – služba požiadavku nespracovala; 503 len pri bezpečnom opakovaní
                Ok(o) if o.stav() == 429 || (o.stav() == 503 && z.opakovanie == Opakovanie::Bezpecne) => {
                    let mut p = o.problem();
                    let cakaj = match p.opakovat_po_s {
                        Some(s) => Duration::from_secs(s).min(NAJDLHSI_RETRY_AFTER),
                        None => {
                            // bez Retry-After: 2 s, 4 s, 8 s … najviac 60 s
                            let c = self.dalsi_odklad;
                            self.dalsi_odklad = (c * 2).min(NAJDLHSI_ODKLAD);
                            c
                        }
                    };
                    p.opakovat_po_s = Some(cakaj.as_secs());
                    if po_429 >= self.najviac_opakovani || cakaj > self.najdlhsie_cakanie {
                        self.nie_skor = Some(Instant::now() + cakaj);
                        return Err(Chyba::Server(p));
                    }
                    po_429 += 1;
                    (self.spanok)(cakaj);
                }
                Ok(o) => {
                    if o.uspech() {
                        self.dalsi_odklad = PRVY_ODKLAD;
                    }
                    return Ok(o);
                }
                Err(Chyba::Siet { odoslane, .. })
                    if !po_sieti
                        && match z.opakovanie {
                            Opakovanie::Bezpecne => true,
                            Opakovanie::PredOdoslanim => !odoslane,
                            Opakovanie::Nikdy => false,
                        } =>
                {
                    po_sieti = true;
                    (self.spanok)(ODSTUP_PO_SIETI);
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// JSON úspešnej odpovede (204 a prázdne telo = `null`); chybový stav → [`Chyba::Server`].
    fn json(&mut self, z: &Ziadost) -> Result<Json, Chyba> {
        let mut o = self.vykonaj(z)?;
        if !o.uspech() {
            return Err(Chyba::Server(o.problem()));
        }
        rozober_json(&o.cele(self.najviac_bajtov)?)
    }

    /// Ako [`Klient::json`], ale 404 = `None` (titul nenájdený nie je chyba).
    fn json_alebo_nic(&mut self, z: &Ziadost) -> Result<Option<Json>, Chyba> {
        match self.json(z) {
            Err(Chyba::Server(p)) if p.stav == 404 => Ok(None),
            r => r.map(Some),
        }
    }

    fn jazyk(&self) -> Option<String> {
        self.jazyk.clone()
    }

    fn polozky(&mut self, z: &Ziadost) -> Result<Vec<Polozka>, Chyba> {
        Ok(rozober_polozky(&self.json(z)?))
    }

    fn jedna(&mut self, z: &Ziadost) -> Result<Polozka, Chyba> {
        rozober_jednu(&self.json(z)?).ok_or_else(|| Chyba::Odpoved("titul bez údajov".into()))
    }

    /// Všetky strany zoznamu po strope koncového bodu (`strop.najviac`), najviac `najviac` položiek –
    /// [`vsetky_strany`]. Príklad: `k.vsetky(STROP_HISTORIE, false, 1000, |k, s| k.historia(None, s))`.
    pub fn vsetky<T>(
        &mut self,
        strop: Strop,
        uplne: bool,
        najviac: usize,
        mut f: impl FnMut(&mut Klient, &Strana) -> Result<Vec<T>, Chyba>,
    ) -> Result<Vec<T>, Chyba> {
        vsetky_strany(strop.najviac, najviac, uplne, |s| f(self, s))
    }

    // ------------------------------------------------------------------------------------ účet

    /// Stav služby (`GET /health` v koreni, bez tokenu): `true` = odpovedá úspechom.
    pub fn zdravie(&mut self) -> Result<bool, Chyba> {
        Ok(self.vykonaj(&ziadosti::zdravie())?.uspech())
    }

    /// Overenie tokenu a prihlásený používateľ (`GET /auth/me`); neplatný token → chyba 401
    /// ([`Chyba::neprihlasene`]).
    pub fn ja(&mut self) -> Result<Pouzivatel, Chyba> {
        Ok(rozober_pouzivatela(&self.json(&ziadosti::ja())?))
    }

    /// Zmena údajov účtu (`PATCH /auth/me`) – polia podľa volajúceho **\[H\]**.
    pub fn uprav_ja(&mut self, zmeny: &[(&str, Json)]) -> Result<Pouzivatel, Chyba> {
        Ok(rozober_pouzivatela(&self.json(&ziadosti::uprav_ja(zmeny))?))
    }

    /// Profil používateľa (`GET /auth/profile`).
    pub fn profil(&mut self) -> Result<Pouzivatel, Chyba> {
        Ok(rozober_pouzivatela(&self.json(&ziadosti::profil())?))
    }

    /// Odhlásenie (`POST /auth/logout`) – služba zruší aj token; klient ho zabudne aj pri chybe.
    pub fn odhlas(&mut self) -> Result<(), Chyba> {
        let r = self.json(&ziadosti::odhlasenie()).map(drop);
        self.token = None;
        r
    }

    /// Tokeny rozhrania (`GET /tokens`, bez tajomstiev).
    pub fn tokeny(&mut self) -> Result<Vec<TokenRozhrania>, Chyba> {
        let j = self.json(&ziadosti::tokeny())?;
        Ok(prvky_zoznamu(&j).into_iter().filter_map(rozober_token_rozhrania).collect())
    }

    /// Nový token rozhrania (`POST /tokens`) – **len so súhlasom vlastníka**; tajný text služba vráti len raz,
    /// `Debug` ho nevypíše. Neočakávaná odpoveď sa do chyby nevypíše (mohla by niesť tajomstvo).
    pub fn token_vytvor(&mut self, nazov: &str) -> Result<NovyToken, Chyba> {
        neprazdne(nazov)?;
        let j = self.json(&ziadosti::token_vytvor(nazov))?;
        rozober_novy_token(&j).ok_or_else(|| Chyba::Odpoved("odpoveď bez nového tokenu".into()))
    }

    /// Zruší token rozhrania (`DELETE /tokens/{id}`).
    pub fn token_zrus(&mut self, id: &str) -> Result<(), Chyba> {
        neprazdne(id)?;
        self.json(&ziadosti::token_zrus(id)).map(drop)
    }

    // ------------------------------------------------------------------------------------ katalóg

    /// Preklad externého id (TMDb, IMDb) na tituly služby (`GET /catalog/lookup`); nenájdené = prázdne.
    /// TMDb má film aj seriál s rovnakým číslom – preto zoznam.
    pub fn vyhladaj_id(&mut self, id: &ExterneId) -> Result<Vec<Polozka>, Chyba> {
        let z = ziadosti::vyhladaj_id(id, self.jazyk().as_deref());
        let Some(j) = self.json_alebo_nic(&z)? else { return Ok(Vec::new()) };
        let v = rozober_polozky(&j);
        Ok(if v.is_empty() { rozober_jednu(&j).into_iter().collect() } else { v })
    }

    /// Hľadanie filmov podľa názvu.
    pub fn hladaj_filmy(&mut self, otazka: &str, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        neprazdne(otazka)?;
        self.polozky(&ziadosti::hladaj(DruhKatalogu::Filmy, otazka, strana, self.jazyk().as_deref()))
    }

    /// Hľadanie seriálov podľa názvu.
    pub fn hladaj_serialy(&mut self, otazka: &str, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        neprazdne(otazka)?;
        self.polozky(&ziadosti::hladaj(DruhKatalogu::Serialy, otazka, strana, self.jazyk().as_deref()))
    }

    /// Objavovanie filmov – trendy, populárne, nové.
    pub fn objav(&mut self, druh: Objav, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::objav(druh, strana, self.jazyk().as_deref()))
    }

    /// Film podľa vnútorného id (`GET /catalog/movies/{id}`).
    pub fn film(&mut self, id: &str) -> Result<Polozka, Chyba> {
        neprazdne(id)?;
        self.jedna(&ziadosti::titul(DruhKatalogu::Filmy, id, self.jazyk().as_deref()))
    }

    /// Seriál so sezónami podľa vnútorného id (`GET /catalog/shows/{id}`).
    pub fn serial(&mut self, id: &str) -> Result<DetailSerialu, Chyba> {
        neprazdne(id)?;
        let j = self.json(&ziadosti::titul(DruhKatalogu::Serialy, id, self.jazyk().as_deref()))?;
        rozober_detail_serialu(&j).ok_or_else(|| Chyba::Odpoved("seriál bez údajov".into()))
    }

    /// Diely sezóny (`GET /catalog/shows/{id}/seasons/{num}`).
    pub fn sezona(&mut self, id: &str, sezona: u32) -> Result<Vec<Polozka>, Chyba> {
        neprazdne(id)?;
        self.polozky(&ziadosti::sezona(id, sezona, self.jazyk().as_deref()))
    }

    /// Titul podľa TMDb (`GET /catalog/{movies|shows}/tmdb/{tmdbId}`) – služba ho prípadne doplní do katalógu;
    /// nenájdený → `None`.
    pub fn import_tmdb(&mut self, druh: DruhKatalogu, tmdb: u64) -> Result<Option<Polozka>, Chyba> {
        let z = ziadosti::import_tmdb(druh, tmdb, self.jazyk().as_deref());
        Ok(self.json_alebo_nic(&z)?.as_ref().and_then(rozober_jednu))
    }

    /// Žánre filmov alebo seriálov.
    pub fn zanre(&mut self, druh: DruhKatalogu) -> Result<Vec<Zaner>, Chyba> {
        Ok(rozober_zanre(&self.json(&ziadosti::zanre(druh, self.jazyk().as_deref()))?))
    }

    /// Filter katalógu (žáner, rok, poradie).
    pub fn filtruj(
        &mut self,
        druh: DruhKatalogu,
        f: &FilterKatalogu,
        strana: &Strana,
    ) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::filtruj(druh, f, strana, self.jazyk().as_deref()))
    }

    // -------------------------------------------------------------------------------- prehrávanie

    /// Prehrávanie (`POST /scrobble`): `postup` v percentách (0–100, obmedzí sa, jedno desatinné miesto).
    /// `stop` nad ~80 % označí pozreté, `clear` odoberie z rozpozeraných.
    pub fn scrobble(&mut self, c: &Ciel, akcia: Akcia, postup: f64) -> Result<OdpovedScrobble, Chyba> {
        s_identifikatormi(c)?;
        Ok(rozober_scrobble(&self.json(&ziadosti::scrobble(c, akcia, postup))?))
    }

    /// Prehrávanie podľa vnútorného id (`POST /scrobble/{movies|episodes}/{id}`) – len start, pause, stop.
    pub fn scrobble_vnutorne(
        &mut self,
        t: &VnutornyTitul,
        akcia: Akcia,
        postup: f64,
    ) -> Result<OdpovedScrobble, Chyba> {
        neprazdne(t.id())?;
        if akcia == Akcia::Zrus {
            return Err(Chyba::Vstup("clear len cez /scrobble s externými id"));
        }
        Ok(rozober_scrobble(&self.json(&ziadosti::scrobble_vnutorne(t, akcia, postup))?))
    }

    /// Rozpozerané miesto titulu podľa vnútorného id (`GET /scrobble/{movies|episodes}/{id}`); nič → `None`.
    pub fn miesto_vnutorne(&mut self, t: &VnutornyTitul) -> Result<Option<StavTitulu>, Chyba> {
        neprazdne(t.id())?;
        Ok(self
            .json_alebo_nic(&ziadosti::miesto_vnutorne(t))?
            .filter(|j| *j != Json::Null)
            .map(|j| rozober_stav(&j)))
    }

    // ------------------------------------------------------------------------------------ pozreté

    /// Označí pozreté (`POST /watched`) – film, diel, sezóna, celý seriál; vráti surovú odpoveď.
    pub fn pozrete(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        s_identifikatormi(c)?;
        self.json(&ziadosti::pozrete(c)).map(surovy)
    }

    /// Zruší pozreté (`DELETE /watched`).
    pub fn zrus_pozrete(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        s_identifikatormi(c)?;
        self.json(&ziadosti::zrus_pozrete(c)).map(surovy)
    }

    fn sync(&mut self, pridat: bool, h: &HromadnePozrete) -> Result<VysledokSync, Chyba> {
        let mut v = VysledokSync::default();
        for d in h.davky(self.davka) {
            let r = rozober_sync(&self.json(&ziadosti::sync(pridat, &d))?);
            v.pridane += r.pridane;
            v.odobrane += r.odobrane;
            v.nenajdene += r.nenajdene;
            v.surovy.extend(r.surovy);
        }
        Ok(v)
    }

    /// Hromadne pozreté (`POST /sync/watched`) po dávkach – počty pridaných a nenájdených spolu.
    pub fn sync_pozrete(&mut self, h: &HromadnePozrete) -> Result<VysledokSync, Chyba> {
        self.sync(true, h)
    }

    /// Hromadne nepozreté (`POST /sync/unwatched`).
    pub fn sync_nepozrete(&mut self, h: &HromadnePozrete) -> Result<VysledokSync, Chyba> {
        self.sync(false, h)
    }

    /// Stav titulu (`GET /state`): film, seriál (`dielov` = počet dielov → postup a ďalší diel), diel.
    pub fn stav(&mut self, c: &Ciel, dielov: Option<u32>) -> Result<StavTitulu, Chyba> {
        s_identifikatormi(c)?;
        if matches!(c, Ciel::Sezona { .. }) {
            return Err(Chyba::Vstup("stav sa pýta na film, seriál alebo diel"));
        }
        Ok(rozober_stav(&self.json(&ziadosti::stav(c, dielov))?))
    }

    /// Postup seriálu s id v tele (`POST /progress`).
    pub fn postup_serialu(
        &mut self,
        serial: &Identifikatory,
        dielov: Option<u32>,
    ) -> Result<StavTitulu, Chyba> {
        if serial.prazdne() {
            return Err(Chyba::Vstup("seriál bez identifikátora"));
        }
        Ok(rozober_stav(&self.json(&ziadosti::postup_serialu(serial, dielov))?))
    }

    // --------------------------------------------------------------------- sledovanie podľa vnútorných id

    fn vnutorny(c: &VnutornyCiel) -> Result<(), Chyba> {
        match c {
            VnutornyCiel::Film(id) | VnutornyCiel::Diel(id) | VnutornyCiel::Serial(id) => neprazdne(id),
            VnutornyCiel::Sezona { serial, .. } => neprazdne(serial),
        }
    }

    /// Označí pozreté podľa vnútorného id (`POST /tracking/…/watch`).
    pub fn pozrete_vnutorne(&mut self, c: &VnutornyCiel) -> Result<Json, Chyba> {
        Klient::vnutorny(c)?;
        self.json(&ziadosti::pozrete_vnutorne(c, true)).map(surovy)
    }

    /// Zruší pozreté podľa vnútorného id (`DELETE /tracking/…/watch`).
    pub fn zrus_pozrete_vnutorne(&mut self, c: &VnutornyCiel) -> Result<Json, Chyba> {
        Klient::vnutorny(c)?;
        self.json(&ziadosti::pozrete_vnutorne(c, false)).map(surovy)
    }

    /// Stav filmu podľa vnútorného id (`GET /tracking/movies/{id}/state`).
    pub fn stav_filmu_vnutorne(&mut self, id: &str) -> Result<StavTitulu, Chyba> {
        neprazdne(id)?;
        Ok(rozober_stav(&self.json(&ziadosti::stav_filmu_vnutorne(id))?))
    }

    /// Postup seriálu a ďalší diel podľa vnútorného id (`GET /tracking/shows/{id}/progress`).
    pub fn postup_serialu_vnutorne(&mut self, id: &str) -> Result<StavTitulu, Chyba> {
        neprazdne(id)?;
        Ok(rozober_stav(&self.json(&ziadosti::postup_serialu_vnutorne(id, self.jazyk().as_deref()))?))
    }

    /// Ďalší diel pre každý rozpozeraný seriál (`GET /tracking/next-up`) – riadok „Ďalší diel“ v Domove.
    pub fn dalsie_diely(&mut self, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::dalsie_diely(strana, self.jazyk().as_deref()))
    }

    /// Štatistiky sledovania (`GET /tracking/stats`).
    pub fn statistiky(&mut self) -> Result<Statistiky, Chyba> {
        Ok(rozober_statistiky(&self.json(&ziadosti::statistiky())?))
    }

    /// História (`GET /tracking/history`) – `druh` = film, diel alebo seriál; strana do 200.
    pub fn historia(&mut self, druh: Option<DruhMedia>, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::historia(druh.as_ref(), strana, self.jazyk().as_deref()))
    }

    /// Celá história po stranách (najviac `najviac` záznamov).
    pub fn historia_cela(
        &mut self,
        druh: Option<DruhMedia>,
        uplne: bool,
        najviac: usize,
    ) -> Result<Vec<Polozka>, Chyba> {
        self.vsetky(STROP_HISTORIE, uplne, najviac, |k, s| k.historia(druh.clone(), s))
    }

    /// Rozpozerané filmy, diely alebo seriály s postupom (`GET /scrobble/…/continue`).
    pub fn rozpozerane(&mut self, druh: Rozpozerane, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::rozpozerane(druh, strana, self.jazyk().as_deref()))
    }

    // ------------------------------------------------------------------- chcem vidieť, obľúbené, hodnotenia

    /// „Chcem vidieť“ (`GET /watchlist`) – strana do 500.
    pub fn chcem_vidiet(&mut self, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::zbierka(Zbierka::ChcemVidiet, strana, self.jazyk().as_deref()))
    }

    /// Pridá do „chcem vidieť“ (`POST /watchlist`).
    pub fn chcem_vidiet_pridaj(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        self.zbierka_zmen(Zbierka::ChcemVidiet, c, true)
    }

    /// Odoberie z „chcem vidieť“ (`DELETE /watchlist`).
    pub fn chcem_vidiet_odober(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        self.zbierka_zmen(Zbierka::ChcemVidiet, c, false)
    }

    /// Je titul v „chcem vidieť“? (`GET /watchlist/status`)
    pub fn chcem_vidiet_stav(&mut self, c: &Ciel) -> Result<StavZaradenia, Chyba> {
        s_identifikatormi(c)?;
        Ok(rozober_stav_zaradenia(&self.json(&ziadosti::zbierka_stav(Zbierka::ChcemVidiet, c))?))
    }

    /// Obľúbené (`GET /favorites`).
    pub fn oblubene(&mut self, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::zbierka(Zbierka::Oblubene, strana, self.jazyk().as_deref()))
    }

    /// Pridá do obľúbených (`POST /favorites`).
    pub fn oblubene_pridaj(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        self.zbierka_zmen(Zbierka::Oblubene, c, true)
    }

    /// Odoberie z obľúbených (`DELETE /favorites`).
    pub fn oblubene_odober(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        self.zbierka_zmen(Zbierka::Oblubene, c, false)
    }

    /// Je titul obľúbený? (`GET /favorites/status`)
    pub fn oblubene_stav(&mut self, c: &Ciel) -> Result<StavZaradenia, Chyba> {
        s_identifikatormi(c)?;
        Ok(rozober_stav_zaradenia(&self.json(&ziadosti::zbierka_stav(Zbierka::Oblubene, c))?))
    }

    fn zbierka_zmen(&mut self, z: Zbierka, c: &Ciel, pridat: bool) -> Result<Json, Chyba> {
        s_identifikatormi(c)?;
        self.json(&ziadosti::zbierka_zmen(z, c, pridat)).map(surovy)
    }

    /// Hodnotenia používateľa (`GET /ratings`) – strana do 100.
    pub fn hodnotenia(&mut self, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::hodnotenia(strana, self.jazyk().as_deref()))
    }

    /// Nastaví alebo prepíše hodnotenie 1–10 (`PUT /ratings`).
    pub fn hodnot(&mut self, c: &Ciel, h: Hodnotenie) -> Result<Json, Chyba> {
        s_identifikatormi(c)?;
        self.json(&ziadosti::hodnot(c, h)).map(surovy)
    }

    /// Zruší hodnotenie (`DELETE /ratings`).
    pub fn hodnotenie_zrus(&mut self, c: &Ciel) -> Result<Json, Chyba> {
        s_identifikatormi(c)?;
        self.json(&ziadosti::hodnotenie_zrus(c)).map(surovy)
    }

    /// Hodnotenie titulu (`GET /ratings/status`).
    pub fn hodnotenie_stav(&mut self, c: &Ciel) -> Result<StavZaradenia, Chyba> {
        s_identifikatormi(c)?;
        Ok(rozober_stav_zaradenia(&self.json(&ziadosti::hodnotenie_stav(c))?))
    }

    /// Nadchádzajúce diely sledovaných seriálov (`GET /calendar/upcoming`) – riadok „Čoskoro“.
    pub fn kalendar(&mut self, strana: &Strana) -> Result<Vec<Polozka>, Chyba> {
        self.polozky(&ziadosti::kalendar(strana, self.jazyk().as_deref()))
    }

    // ------------------------------------------------------------------------------- vlastné zoznamy

    /// Vlastné zoznamy (`GET /lists`).
    pub fn zoznamy(&mut self) -> Result<Vec<Zoznam>, Chyba> {
        let j = self.json(&ziadosti::zoznamy(self.jazyk().as_deref()))?;
        Ok(prvky_zoznamu(&j).into_iter().filter_map(rozober_zoznam).collect())
    }

    /// Detail zoznamu so stranou položiek (`GET /lists/{id}`) – strana do 500, `item_count` = celkom.
    pub fn zoznam(&mut self, id: &str, strana: &Strana) -> Result<DetailZoznamu, Chyba> {
        neprazdne(id)?;
        let j = self.json(&ziadosti::zoznam(id, strana, self.jazyk().as_deref()))?;
        rozober_detail_zoznamu(&j).ok_or_else(|| Chyba::Odpoved("zoznam bez id".into()))
    }

    /// Celý zoznam po stranách: koniec podľa `item_count` (celkový počet), inak pri kratšej strane; najviac
    /// `najviac` položiek.
    pub fn zoznam_cely(&mut self, id: &str, uplne: bool, najviac: usize) -> Result<DetailZoznamu, Chyba> {
        let velkost = STROP_POLOZIEK_ZOZNAMU.najviac;
        let mut d = self.zoznam(id, &Strana { limit: Some(velkost), offset: 0, uplne })?;
        loop {
            let n = d.polozky.len();
            let koniec = match d.zoznam.pocet {
                Some(celkom) => n >= celkom as usize,
                None => n % velkost as usize != 0,
            };
            if koniec || n >= najviac {
                d.polozky.truncate(najviac);
                return Ok(d);
            }
            let dalsia = self.zoznam(id, &Strana { limit: Some(velkost), offset: n as u32, uplne })?;
            if dalsia.polozky.is_empty() {
                return Ok(d);
            }
            d.polozky.extend(dalsia.polozky);
        }
    }

    /// Nový zoznam (`POST /lists`) – názov je povinný.
    pub fn zoznam_vytvor(&mut self, u: &UdajeZoznamu) -> Result<Zoznam, Chyba> {
        neprazdne(u.nazov.as_deref().unwrap_or(""))?;
        let j = self.json(&ziadosti::zoznam_vytvor(u))?;
        rozober_zoznam(&j).ok_or_else(|| Chyba::Odpoved("nový zoznam bez id".into()))
    }

    /// Zmení názov, popis alebo viditeľnosť (`PATCH /lists/{id}`); odpoveď bez zoznamu (204) → `None`.
    pub fn zoznam_uprav(&mut self, id: &str, u: &UdajeZoznamu) -> Result<Option<Zoznam>, Chyba> {
        neprazdne(id)?;
        Ok(rozober_zoznam(&self.json(&ziadosti::zoznam_uprav(id, u))?))
    }

    /// Zmaže zoznam (`DELETE /lists/{id}`).
    pub fn zoznam_zmaz(&mut self, id: &str) -> Result<(), Chyba> {
        neprazdne(id)?;
        self.json(&ziadosti::zoznam_zmaz(id)).map(drop)
    }

    /// Kópia verejného zoznamu (`POST /lists/{id}/copy`) – nový vlastný zoznam.
    pub fn zoznam_kopiruj(&mut self, id: &str) -> Result<Zoznam, Chyba> {
        neprazdne(id)?;
        let j = self.json(&ziadosti::zoznam_kopiruj(id))?;
        rozober_zoznam(&j).ok_or_else(|| Chyba::Odpoved("kópia zoznamu bez id".into()))
    }

    /// Pridá titul do zoznamu podľa externých id (`POST /lists/{id}/items`).
    pub fn zoznam_pridaj(&mut self, id: &str, c: &Ciel) -> Result<Json, Chyba> {
        neprazdne(id)?;
        s_identifikatormi(c)?;
        self.json(&ziadosti::zoznam_pridaj(id, c)).map(surovy)
    }

    /// Odoberie položku zo zoznamu (`DELETE /lists/{id}/items`, `media_type` a `media_id`).
    pub fn zoznam_odober(&mut self, id: &str, p: &PolozkaZoznamu) -> Result<Json, Chyba> {
        neprazdne(id)?;
        neprazdne(&p.id)?;
        self.json(&ziadosti::zoznam_odober(id, p)).map(surovy)
    }

    /// Presunie položku na poradie `pozicia` (`PUT /lists/{id}/items/position`).
    pub fn zoznam_poradie(&mut self, id: &str, p: &PolozkaZoznamu, pozicia: u32) -> Result<Json, Chyba> {
        neprazdne(id)?;
        neprazdne(&p.id)?;
        self.json(&ziadosti::zoznam_poradie(id, p, pozicia)).map(surovy)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    struct Nic;
    impl Prenos for Nic {
        fn posli(
            &mut self,
            _: Metoda,
            _: &Url,
            _: &[(&str, &str)],
            _: Option<&[u8]>,
        ) -> Result<Odpoved, Chyba> {
            Err(Chyba::Siet {
                chyba: http::Chyba::Spojenie(std::io::ErrorKind::ConnectionRefused.into()),
                odoslane: false,
            })
        }
    }

    #[test]
    fn adresa_token_a_vstup() {
        let k = Klient::novy("https://sluzba.priklad:8443/", Some("TAJNY-TOKEN"), Box::new(Nic)).unwrap();
        assert_eq!(k.url(&ziadosti::ja()).unwrap().cesta, "/api/v1/auth/me");
        assert_eq!(k.url(&ziadosti::zdravie()).unwrap().cesta, "/health", "stav v koreni služby");
        let v = format!("{k:?}");
        assert!(!v.contains("TAJNY") && !v.contains("priklad"), "{v}");
        let k2 = Klient::novy("http://10.0.0.5:8080/sluzba", None, Box::new(Nic)).unwrap();
        assert_eq!(k2.url(&ziadosti::statistiky()).unwrap().cesta, "/sluzba/api/v1/tracking/stats");
        assert!(matches!(Klient::novy("ftp://x", None, Box::new(Nic)), Err(Chyba::Adresa(_))));
        assert!(matches!(Klient::novy("http://x/?a=1", None, Box::new(Nic)), Err(Chyba::Adresa(_))));
        assert!(matches!(Klient::novy("http://x", Some("a\nb"), Box::new(Nic)), Err(Chyba::Token)));
        let mut k = k2;
        assert!(matches!(k.ja(), Err(Chyba::Token)), "bez tokenu sa nič neposiela");
        k.nastav_token(Some("t")).unwrap();
        assert!(matches!(
            k.hodnot(&Ciel::Film(Identifikatory::default()), Hodnotenie::nove(5).unwrap()),
            Err(Chyba::Vstup(_))
        ));
        assert!(matches!(k.film(" "), Err(Chyba::Vstup(_))));
        assert!(matches!(
            k.scrobble_vnutorne(&VnutornyTitul::Film("1".into()), Akcia::Zrus, 0.0),
            Err(Chyba::Vstup(_))
        ));
    }

    #[test]
    fn opakovanie_po_chybe_siete() {
        // spojenie sa nenadviazalo: čítanie a scrobble raz zopakuje, POST /watched nie
        let cakania = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let c = cakania.clone();
        let mut k = Klient::novy("http://h", Some("t"), Box::new(Nic))
            .unwrap()
            .s_cakanim(Box::new(move |d| c.lock().unwrap().push(d)));
        let film = Ciel::Film(Identifikatory::tmdb(1));
        assert!(matches!(k.statistiky(), Err(Chyba::Siet { odoslane: false, .. })));
        assert!(k.scrobble(&film, Akcia::Start, 0.0).is_err());
        assert!(k.pozrete(&film).is_err());
        assert_eq!(cakania.lock().unwrap().len(), 2, "GET a scrobble po jednom zopakovaní, POST nikdy");
    }

    #[test]
    fn retry_after() {
        assert_eq!(rozober_retry_after(" 120 ", 0), Some(120));
        // 6. 11. 1994 08:49:37 GMT = 784111777 (RFC 9110 5.6.7)
        assert_eq!(rozober_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_777 - 30), Some(30));
        assert_eq!(
            rozober_retry_after("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_777 + 5),
            Some(0),
            "minulosť"
        );
        assert_eq!(rozober_retry_after("Thu, 01 Jan 1970 00:00:10 GMT", 0), Some(10));
        assert_eq!(rozober_retry_after("Wed, 03 Dec 2026 12:00:00 GMT", 1_796_299_200 - 1), Some(1));
        for zle in [
            "",
            "-1",
            "1.5",
            "Sunday, 06-Nov-94 08:49:37 GMT",
            "Sun, 06 Nov 1994 25:49:37 GMT",
            "Sun, 06 Xyz 1994 08:49:37 GMT",
        ] {
            assert_eq!(rozober_retry_after(zle, 0), None, "{zle}");
        }
    }

    #[test]
    fn strankovanie() {
        // 7 položiek po 3: strany 3, 3, 1 → koniec pri kratšej
        let mut otazky = Vec::new();
        let v = vsetky_strany(3, 100, false, |s| {
            otazky.push((s.limit, s.offset));
            Ok((s.offset..(s.offset + 3).min(7)).collect::<Vec<u32>>())
        })
        .unwrap();
        assert_eq!(v, (0..7).collect::<Vec<_>>());
        assert_eq!(otazky, [(Some(3), 0), (Some(3), 3), (Some(3), 6)]);
        // presne násobok – prázdna strana na konci
        let mut n = 0;
        let v = vsetky_strany(2, 100, true, |s| {
            n += 1;
            assert!(s.uplne);
            Ok((s.offset..(s.offset + 2).min(4)).collect::<Vec<u32>>())
        })
        .unwrap();
        assert_eq!((v.len(), n), (4, 3));
        // služba nevzala limit do úvahy (dlhšia strana) – koniec; strop počtu
        assert_eq!(vsetky_strany(2, 100, false, |_| Ok(vec![1, 2, 3])).unwrap().len(), 3);
        assert_eq!(vsetky_strany(2, 5, false, |_| Ok(vec![1, 2])).unwrap().len(), 5);
    }
}
