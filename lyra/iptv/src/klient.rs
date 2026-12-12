//! Klient IPTV: zoznam M3U, rozhranie Xtream (`player_api.php`) a program XMLTV. Sieť je za rozhraním
//! [`Prenos`] – na krabičke a počítači [`PrenosSiete`] (vlastné HTTP/1.1 a TLS 1.3 z `orchidea-siet`), v skúškach
//! pamäťový prenos bez siete. Rovnaký vzor ako klient S3 (`lyra-s3`) a sledovania pozretého (`lyra-pozrete`).
//!
//! **Chladne:** nič nebeží na pozadí, nič sa neopakuje samo; presmerovania (301, 302, 303, 307, 308) najviac 5,
//! nikdy z `https://` na `http://` ([`orchidea_siet::http::Url::spoj`]). Každé telo má limit ([`Limity`]).
//!
//! **H59 – trvalé spojenia:** [`PrenosSiete`] posiela požiadavky cez bazén spojení procesu
//! (`orchidea_siet::bazen`, RFC 9112 9.3) – účet, kategórie, zoznamy a krátky program Xtream, M3U aj XMLTV idú na
//! ten istý server bez nového TCP a výmeny TLS. Veľké telo (M3U, XMLTV) ide prúdom ako doteraz; spojenie sa vráti
//! až po dočítaní. Krátke telo (do 64 KiB – presmerovanie, chyba, kategórie) sa prečíta hneď, aby spojenie
//! ostalo, aj keď ho klient zahodí neprečítané.
//! Počty spojení: [`Klient::spojenia`] (len čísla).

use std::io::{self, Read};
use std::net::IpAddr;
use std::time::Duration;

use orchidea_media::m3u::{self, DruhZoznamu, Stanica, ZoznamStanic};
use orchidea_media::xtream::{self as mx, KategoriaXtream, PrihlasenieXtream, StanicaXtream, UcetXtream};
use orchidea_siet::bazen::{self, Bazen};
use orchidea_siet::http::{self, Hlavicka, Url};
use orchidea_siet::tls::Overovac;

use crate::chyba::Chyba;
use crate::model::ZoznamIptv;
use crate::xmltv::{FiltrProgramu, LimityProgramu, Program, Relacia, rozober_program};
use crate::xtream::{
    DetailFilmu, DetailSerialu, DruhObsahu, FilmXtream, SerialXtream, rozober_detail_filmu,
    rozober_detail_serialu, rozober_filmy, rozober_kratke_epg, rozober_serialy,
};
use crate::zdroje::{Zdroj, ZdrojIptv};

/// Odpoveď servera: hlavička a telo na čítanie prúdom.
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

    /// Celé telo, najviac `najviac` bajtov (viac je [`Chyba::Limit`] – ochrana pamäte krabičky).
    pub fn cele(&mut self, najviac: usize) -> Result<Vec<u8>, Chyba> {
        let mut v = Vec::new();
        (&mut self.telo)
            .take(najviac as u64 + 1)
            .read_to_end(&mut v)
            .map_err(|e| Chyba::Siet(format!("čítanie odpovede: {e}")))?;
        if v.len() > najviac {
            return Err(Chyba::Limit(format!("odpoveď je väčšia ako {najviac} B")));
        }
        Ok(v)
    }
}

/// Odoslanie jednej požiadavky GET (bez presmerovania – to rieši [`Klient`]).
pub trait Prenos {
    /// Pošle požiadavku a vráti odpoveď (aj chybový stav a presmerovanie – rozhodne klient). Chyba siete je
    /// [`Chyba::Siet`] alebo [`Chyba::Adresa`] **bez hesla** ([`Chyba::zo_siete`]).
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba>;

    /// **H131 (nález H129 d2):** ako [`Prenos::posli`] pre zoznam (M3U, XMLTV, EPG, JSON Xtream) – telo do konca
    /// spojenia bez close_notify (TLS) sa prijme s upozornením ([`RIADOK_BEZ_CLOSE_NOTIFY`]); obrázky (logá,
    /// plagáty) a ostatné idú cez [`Prenos::posli`] prísne (skrátené telo = chyba). Predvolene ako `posli`.
    fn posli_zoznam(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.posli(url, polia)
    }

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania – len čísla; prenos bez bazéna
    /// (skúšky, bez siete) `(0, 0)`.
    fn spojenia(&mut self) -> (usize, usize) {
        (0, 0)
    }
}

/// Preklad mena servera na adresy.
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// H59: najväčšie telo odpovede, ktoré sa prečíta hneď do pamäte (spojenie ostane v bazéne, aj keď ho klient
/// nečíta); dlhšie ide prúdom.
const KRATKE_TELO: u64 = 64 << 10;

/// Prenos cez sieť: vlastné HTTP/1.1 (`orchidea_siet::http`) a pri `https://` TLS 1.3 s overením servera. Mená
/// prekladá systém ([`http::preloz_systemom`]) alebo prekladač volajúceho (KLÍČ – vlastné DNS). H59: spojenia
/// z bazéna procesu (`orchidea_siet::bazen::spolocny`) – preklad mena a výmena TLS len pri novom spojení.
pub struct PrenosSiete {
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní (pomalé servery programu XMLTV)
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
            necinnost: Duration::from_secs(30),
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

impl PrenosSiete {
    /// `zoznam` – H131: telo bez close_notify prijať (zoznam), inak prísne.
    fn posli_s(&mut self, url: &Url, polia: &[(&str, &str)], zoznam: bool) -> Result<Odpoved, Chyba> {
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        // H59: GET z bazéna (živé nečinné spojenie, inak nové; po zavretom raz znova na novom)
        let mut o = bazen::ziadaj(self.bazen, http::Metoda::Get, url, polia, None, &mut *self.preloz, &n)
            .map_err(|z| Chyba::zo_siete(z.chyba))?;
        // H126 (nález H125 bod 4): zoznamy (M3U, XMLTV, EPG, zoznamy Xtream v JSON) – telo do konca spojenia od
        // servera, ktorý close_notify neposiela, sa prijme s upozornením do denníka (skrátený JSON, XMLTV či .gz
        // rozbor aj tak odmietne, M3U po posledný úplný riadok – `nacitaj_m3u`, H135); S3 a aktualizácie ostávajú
        // prísne (iný klient). H131 (nález H129 d2): logá a plagáty prísne (predvolené – skrátený obrázok nie)
        if zoznam {
            o.telo.koniec_bez_close_notify(http::KoniecBezCloseNotify::Prijat(upozorni_bez_close_notify));
        }
        if o.znova {
            self.spojenia.1 += 1;
        } else {
            self.spojenia.0 += 1;
        }
        // krátke telo hneď do pamäte – spojenie sa vráti, aj keď klient odpoveď (presmerovanie, chybu) zahodí
        // neprečítanú; dlhé (M3U, XMLTV) ide prúdom a spojenie sa vráti až po dočítaní
        let telo =
            o.telo.kratke_do_pamate(KRATKE_TELO).map_err(|e| Chyba::zo_siete(http::Chyba::Spojenie(e)))?;
        Ok(Odpoved { hlavicka: o.hlavicka, telo })
    }
}

impl Prenos for PrenosSiete {
    fn posli(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.posli_s(url, polia, false)
    }

    fn posli_zoznam(&mut self, url: &Url, polia: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        self.posli_s(url, polia, true)
    }

    fn spojenia(&mut self) -> (usize, usize) {
        std::mem::take(&mut self.spojenia)
    }
}

/// **H126:** riadok denníka – zoznam IPTV prišiel cez TLS bez close_notify (prijatý, môže byť skrátený). Bez
/// adresy a prihlasovacích údajov.
pub const RIADOK_BEZ_CLOSE_NOTIFY: &str =
    "IPTV_UPOZORNENIE zoznam: telo bez close_notify (TLS, do konca spojenia) – prijaté, môže byť skrátené";

/// H131: telá bez close_notify v procese (počítadlo riadka [`RIADOK_BEZ_CLOSE_NOTIFY`]).
static BEZ_CLOSE_NOTIFY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// H131: telá bez close_notify prečítané v tomto vlákne – `nacitaj_m3u` tak spozná svoje telo (číta ho samo).
    static BEZ_CLOSE_NOTIFY_VLAKNA: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn upozorni_bez_close_notify() {
    BEZ_CLOSE_NOTIFY_VLAKNA.with(|c| c.set(c.get().wrapping_add(1)));
    let n = BEZ_CLOSE_NOTIFY.fetch_add(1, std::sync::atomic::Ordering::Relaxed).saturating_add(1);
    if let Some(r) = riadok_bez_close_notify(n) {
        println!("{r}");
    }
}

/// **H131 (nález H129 d2):** riadok upozornenia pre `n`-té telo bez close_notify v procese – prvé raz, potom len
/// pri 10., 100., 1000. … (počítadlo `pocet=`); server, ktorý close_notify neposiela vôbec, tak nezahltí denník
/// riadkom pri každom programe stanice.
fn riadok_bez_close_notify(n: u64) -> Option<String> {
    let mut m = 1u64;
    while m < n {
        m = m.saturating_mul(10);
    }
    (m == n).then(|| format!("{RIADOK_BEZ_CLOSE_NOTIFY} pocet={n}"))
}

/// **H135 (nález H134 d2):** telo M3U bez close_notify, ktoré nekončí `\n` – odreže neúplný posledný riadok (môže
/// byť odrezaná adresa poslednej stanice); vráti počet odrezaných bajtov, `None` = telo končí `\n` (úplné).
fn odrez_neuplny_koniec(b: &mut Vec<u8>) -> Option<usize> {
    if b.is_empty() || b.ends_with(b"\n") {
        return None;
    }
    let ponechat = b.iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1);
    let n = b.len() - ponechat;
    b.truncate(ponechat);
    Some(n)
}

/// H135: riadok denníka – neúplný koniec zoznamu M3U vynechaný (počty, bez adresy a obsahu riadka).
fn riadok_odrezany_koniec(bajtov: usize, stanic: usize) -> String {
    format!(
        "IPTV_UPOZORNENIE zoznam M3U: telo bez close_notify bez koncového \\n – neúplný posledný riadok ({bajtov} B) \
         vynechaný, staníc {stanic}"
    )
}

/// Limity tiel odpovedí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limity {
    /// zoznam M3U (veľkí poskytovatelia ≈ 30 MB)
    pub bajtov_m3u: usize,
    /// odpoveď JSON služby Xtream – zoznam všetkých filmov má desiatky MB; obrazovky preto majú žiadať po
    /// kategóriách
    pub bajtov_json: usize,
    /// program XMLTV
    pub program: LimityProgramu,
}

impl Default for Limity {
    fn default() -> Self {
        Limity { bajtov_m3u: m3u::NAJVIAC_BAJTOV, bajtov_json: 32 << 20, program: LimityProgramu::default() }
    }
}

/// **H253:** celý katalóg VOD druhu ([`Klient::xtream_katalog_s_casom`]).
#[derive(Debug, Clone)]
pub enum Katalog {
    Filmy(Vec<FilmXtream>),
    Serialy(Vec<SerialXtream>),
}

/// Klient IPTV – jeden pre všetky zdroje; prihlasovacie údaje dáva volajúci pri každom volaní (zo
/// [`crate::ZoznamZdrojov`]). `Debug` nič tajné nevypíše.
pub struct Klient {
    prenos: Box<dyn Prenos + Send>,
    pub limity: Limity,
    /// pole `User-Agent` požiadaviek; `None` = predvolené `ORCHIDEA/0.1` **\[H\]** – niektoré služby neznámych
    /// klientov odmietajú
    pub user_agent: Option<String>,
}

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Klient IPTV ({:?})", self.limity)
    }
}

/// Stavy presmerovania (RFC 9110 15.4).
fn je_presmerovanie(stav: u16) -> bool {
    matches!(stav, 301 | 302 | 303 | 307 | 308)
}

impl Klient {
    pub fn novy(prenos: Box<dyn Prenos + Send>) -> Klient {
        Klient { prenos, limity: Limity::default(), user_agent: None }
    }

    /// Klient cez sieť ([`PrenosSiete`]).
    pub fn cez_siet(overenie: Option<Box<dyn Overovac + Send + Sync>>) -> Klient {
        Klient::novy(Box::new(PrenosSiete::novy(overenie)))
    }

    /// H59: odpovede na (novom, znovu použitom) spojení od posledného volania ([`Prenos::spojenia`]).
    pub fn spojenia(&mut self) -> (usize, usize) {
        self.prenos.spojenia()
    }

    /// GET s presmerovaniami; vráti úspešnú odpoveď (2xx) a adresu, z ktorej prišla. Chybový stav → [`Chyba::Stav`].
    /// `zoznam` – H131: [`Prenos::posli_zoznam`] (telo bez close_notify sa prijme), inak [`Prenos::posli`].
    fn otvor_s_adresou(&mut self, adresa: &str, zoznam: bool) -> Result<(Odpoved, Url), Chyba> {
        let mut url = Url::rozober(adresa).map_err(Chyba::zo_siete)?;
        let mut polia: Vec<(&str, &str)> = Vec::new();
        if let Some(u) = &self.user_agent {
            polia.push(("User-Agent", u));
        }
        for _ in 0..=http::NAJVIAC_PRESMEROVANI {
            let o = if zoznam {
                self.prenos.posli_zoznam(&url, &polia)?
            } else {
                self.prenos.posli(&url, &polia)?
            };
            let stav = o.stav();
            if je_presmerovanie(stav)
                && let Some(kam) = o.hlavicka.pole("location").map(str::to_string)
            {
                drop(o);
                let novy = url.spoj(&kam).map_err(Chyba::zo_siete)?;
                // H115: na iný pôvod bez prihlasovacích polí (dnes ide len User-Agent – pre istotu aj tu)
                http::polia_po_presmerovani(&mut polia, &url, &novy);
                url = novy;
                continue;
            }
            if !(200..300).contains(&stav) {
                return Err(Chyba::Stav(stav));
            }
            return Ok((o, url));
        }
        Err(Chyba::Siet("priveľa presmerovaní".into()))
    }

    /// Otvorí adresu (GET s presmerovaniami) – telo na čítanie prúdom. Chybový stav → [`Chyba::Stav`]. H131: prísne
    /// – telo bez close_notify (TLS) je chyba (logá, plagáty); zoznam cez [`Klient::otvor_zoznam`].
    pub fn otvor(&mut self, adresa: &str) -> Result<Odpoved, Chyba> {
        self.otvor_s_adresou(adresa, false).map(|(o, _)| o)
    }

    /// **H131:** ako [`Klient::otvor`] pre zoznam (XMLTV, EPG, JSON) – telo bez close_notify sa prijme s upozornením.
    pub fn otvor_zoznam(&mut self, adresa: &str) -> Result<Odpoved, Chyba> {
        self.otvor_s_adresou(adresa, true).map(|(o, _)| o)
    }

    // ------------------------------------------------------------------------------------------- M3U

    /// Stiahne a rozloží zoznam staníc M3U. Relatívne adresy sa riešia voči adrese zoznamu po presmerovaniach
    /// (RFC 3986 5). Adresa jedného prúdu HLS (zoznam s `#EXT-X-…`) dá zoznam s jednou stanicou. Odpoveď bez
    /// `#EXTM3U`, v ktorej položky nie sú adresy (napr. stránka HTML), je chyba.
    pub fn nacitaj_m3u(&mut self, adresa: &str) -> Result<ZoznamStanic, Chyba> {
        let (mut o, url) = self.otvor_s_adresou(adresa, true)?;
        let pred = BEZ_CLOSE_NOTIFY_VLAKNA.with(std::cell::Cell::get);
        let mut b = o.cele(self.limity.bajtov_m3u)?;
        drop(o);
        // H131 (nález H129 d2): telo do konca spojenia bez close_notify môže byť skrátené. H135 (nález H134 d2):
        // bez koncového `\n` sa zoznam neodmietne celý (mnohé M3U posledný riadok neukončujú) – prijme sa po
        // posledný úplný riadok, neúplný koniec (možno odrezaná adresa) sa zahodí; `#EXTINF` bez adresy rozbor
        // vynechá (odchýlka). Pamäť staníc pri veľkom úbytku chráni príznak `ZoznamIptv::bez_close_notify`.
        let mut odrezane = None;
        if BEZ_CLOSE_NOTIFY_VLAKNA.with(std::cell::Cell::get) != pred {
            odrezane = odrez_neuplny_koniec(&mut b);
        }
        let t = m3u::dekoduj(&b)?;
        drop(b);
        let zaklad = url.to_string();
        match m3u::druh(&t.text) {
            DruhZoznamu::Stanice => {
                // bez hlavičky #EXTM3U musí byť každá položka úplná adresa (inak je to napr. stránka HTML)
                let hlavicka = t.text.trim_start().starts_with("#EXTM3U");
                let mut polozky =
                    t.text.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#'));
                if !hlavicka && !polozky.all(|r| r.contains("://")) {
                    return Err(Chyba::Odpoved("odpoveď nie je zoznam M3U".into()));
                }
                let mut z = m3u::rozober_stanice(&t.text, &zaklad)?;
                if !hlavicka && z.stanice.is_empty() {
                    return Err(Chyba::Odpoved("odpoveď nie je zoznam M3U".into()));
                }
                z.odchylky.extend(t.odchylky);
                if let Some(n) = odrezane {
                    println!("{}", riadok_odrezany_koniec(n, z.stanice.len()));
                    z.odchylky
                        .push(format!("neúplný posledný riadok ({n} B) vynechaný – telo bez close_notify"));
                }
                Ok(z)
            }
            DruhZoznamu::HlsHlavny | DruhZoznamu::HlsMedialny => {
                let meno = url.cesta.split('?').next().unwrap_or("").rsplit('/').find(|u| !u.is_empty());
                let stanica = Stanica {
                    meno: meno.unwrap_or("Prúd HLS").to_string(),
                    adresa: adresa.trim().to_string(),
                    ..Stanica::default()
                };
                Ok(ZoznamStanic { stanice: vec![stanica], odchylky: t.odchylky, ..ZoznamStanic::default() })
            }
        }
    }

    // ---------------------------------------------------------------------------------------- Xtream

    /// Odpoveď `player_api.php`; 401 a 403 = odmietnuté prihlásenie **\[H\]** (väčšina služieb odpovie 200
    /// s `auth` = 0).
    fn api(
        &mut self,
        p: &PrihlasenieXtream,
        akcia: Option<&str>,
        parametre: &[(&str, &str)],
    ) -> Result<Vec<u8>, Chyba> {
        let a = p.adresa_api(akcia, parametre);
        let najviac = self.limity.bajtov_json;
        match self.otvor_zoznam(&a) {
            Ok(mut o) => o.cele(najviac),
            Err(Chyba::Stav(401 | 403)) => Err(Chyba::Prihlasenie(None)),
            Err(e) => Err(e),
        }
    }

    /// Prihlásenie a údaje účtu (`player_api.php` bez akcie). `auth` = 0 → [`Chyba::Prihlasenie`] so stavom účtu.
    pub fn xtream_ucet(&mut self, p: &PrihlasenieXtream) -> Result<UcetXtream, Chyba> {
        let b = self.api(p, None, &[])?;
        let u = mx::rozober_ucet(&b)?;
        if !u.prihlaseny {
            return Err(Chyba::Prihlasenie(u.stav));
        }
        Ok(u)
    }

    /// Kategórie živých staníc, filmov alebo seriálov.
    pub fn xtream_kategorie(
        &mut self,
        p: &PrihlasenieXtream,
        druh: DruhObsahu,
    ) -> Result<Vec<KategoriaXtream>, Chyba> {
        let b = self.api(p, Some(druh.akcia_kategorii()), &[])?;
        Ok(mx::rozober_kategorie(&b)?)
    }

    /// Živé stanice (`get_live_streams`), voliteľne len jednej kategórie.
    pub fn xtream_zive(
        &mut self,
        p: &PrihlasenieXtream,
        kategoria: Option<&str>,
    ) -> Result<Vec<StanicaXtream>, Chyba> {
        let par: Vec<(&str, &str)> = kategoria.map(|k| ("category_id", k)).into_iter().collect();
        let b = self.api(p, Some("get_live_streams"), &par)?;
        Ok(mx::rozober_stanice(&b)?)
    }

    /// Filmy (`get_vod_streams`), voliteľne len jednej kategórie (odporúčané – zoznam všetkých je veľký).
    pub fn xtream_filmy(
        &mut self,
        p: &PrihlasenieXtream,
        kategoria: Option<&str>,
    ) -> Result<Vec<FilmXtream>, Chyba> {
        let par: Vec<(&str, &str)> = kategoria.map(|k| ("category_id", k)).into_iter().collect();
        rozober_filmy(&self.api(p, Some("get_vod_streams"), &par)?)
    }

    /// **H253:** ako [`Self::xtream_filmy`] a [`Self::xtream_serialy`] celého druhu – navyše čas siete (ms, po celú
    /// odpoveď) a jej veľkosť (bajty) do denníka: koľko trvá sieť a koľko rozbor JSON.
    pub fn xtream_katalog_s_casom(
        &mut self,
        p: &PrihlasenieXtream,
        filmy: bool,
    ) -> Result<(Katalog, u128, usize), Chyba> {
        let t = std::time::Instant::now();
        let b = self.api(p, Some(if filmy { "get_vod_streams" } else { "get_series" }), &[])?;
        let siet = t.elapsed().as_millis();
        let k =
            if filmy { Katalog::Filmy(rozober_filmy(&b)?) } else { Katalog::Serialy(rozober_serialy(&b)?) };
        Ok((k, siet, b.len()))
    }

    /// Podrobnosti filmu (`get_vod_info`).
    pub fn xtream_film(&mut self, p: &PrihlasenieXtream, id: u64) -> Result<DetailFilmu, Chyba> {
        let id_t = id.to_string();
        rozober_detail_filmu(&self.api(p, Some("get_vod_info"), &[("vod_id", &id_t)])?, id)
    }

    /// Seriály (`get_series`), voliteľne len jednej kategórie.
    pub fn xtream_serialy(
        &mut self,
        p: &PrihlasenieXtream,
        kategoria: Option<&str>,
    ) -> Result<Vec<SerialXtream>, Chyba> {
        let par: Vec<(&str, &str)> = kategoria.map(|k| ("category_id", k)).into_iter().collect();
        rozober_serialy(&self.api(p, Some("get_series"), &par)?)
    }

    /// Sezóny a diely seriálu (`get_series_info`).
    pub fn xtream_serial(&mut self, p: &PrihlasenieXtream, id: u64) -> Result<DetailSerialu, Chyba> {
        let id_t = id.to_string();
        rozober_detail_serialu(&self.api(p, Some("get_series_info"), &[("series_id", &id_t)])?, id)
    }

    /// Krátky program stanice (`get_short_epg`) – teraz a ďalej bez veľkého XMLTV; `najviac` = počet relácií
    /// (`limit`).
    pub fn xtream_kratke_epg(
        &mut self,
        p: &PrihlasenieXtream,
        stream_id: u64,
        najviac: Option<u32>,
    ) -> Result<Vec<Relacia>, Chyba> {
        let id_t = stream_id.to_string();
        let n_t = najviac.map(|n| n.to_string());
        let mut par = vec![("stream_id", id_t.as_str())];
        if let Some(n) = &n_t {
            par.push(("limit", n));
        }
        rozober_kratke_epg(&self.api(p, Some("get_short_epg"), &par)?)
    }

    // ------------------------------------------------------------------------------------------ spolu

    /// Stanice zdroja na obrazovku: M3U (zoznam), Xtream (účet → prípona prúdu, kategórie, všetky živé stanice).
    pub fn stanice(&mut self, z: &ZdrojIptv) -> Result<ZoznamIptv, Chyba> {
        match &z.zdroj {
            Zdroj::M3u { adresa, epg } => {
                // H135 (nález H134 d1): telo bez close_notify (počítadlo vlákna) – príznak pre pamäť staníc
                let pred = BEZ_CLOSE_NOTIFY_VLAKNA.with(std::cell::Cell::get);
                let m = self.nacitaj_m3u(adresa)?;
                let mut v = ZoznamIptv::z_m3u(&z.id, &m, epg.as_deref());
                v.bez_close_notify = BEZ_CLOSE_NOTIFY_VLAKNA.with(std::cell::Cell::get) != pred;
                Ok(v)
            }
            Zdroj::Xtream { server, meno, heslo } => {
                let p =
                    PrihlasenieXtream { server: server.clone(), meno: meno.clone(), heslo: heslo.clone() };
                let u = self.xtream_ucet(&p)?;
                let k = self.xtream_kategorie(&p, DruhObsahu::Zive)?;
                let s = self.xtream_zive(&p, None)?;
                Ok(ZoznamIptv::z_xtream(&z.id, &p, u.pripona(), &k, &s))
            }
        }
    }

    /// Program XMLTV z adresy (aj zbalený `.xml.gz`) – prúdom, s oknom a filtrom staníc.
    pub fn program(&mut self, adresa: &str, filter: &FiltrProgramu) -> Result<Program, Chyba> {
        let mut o = self.otvor_zoznam(adresa)?;
        rozober_program(&mut o.telo, filter.clone(), self.limity.program)
    }

    /// Program staníc zoznamu: všetky adresy [`ZoznamIptv::program`] v poradí, zlúčené; filter bez staníc sa
    /// obmedzí na stanice zoznamu ([`ZoznamIptv::epg_idy`]). Adresa, ktorá zlyhá, sa započíta do
    /// [`Program::nenacitanych`]; keď zlyhajú všetky, vráti sa posledná chyba.
    pub fn program_zdroja(&mut self, zoznam: &ZoznamIptv, filter: &FiltrProgramu) -> Result<Program, Chyba> {
        let mut f = filter.clone();
        if f.kanaly.is_none() {
            f.kanaly = Some(zoznam.epg_idy());
        }
        let mut vysledok: Option<Program> = None;
        let mut posledna = None;
        let mut zlyhalo = 0;
        for a in &zoznam.program {
            match self.program(a.odkaz(), &f) {
                Ok(p) => match &mut vysledok {
                    Some(v) => v.zluc(p),
                    None => vysledok = Some(p),
                },
                Err(e) => {
                    zlyhalo += 1;
                    posledna = Some(e);
                }
            }
        }
        match (vysledok, posledna) {
            (Some(mut p), _) => {
                p.nenacitanych += zlyhalo;
                Ok(p)
            }
            (None, Some(e)) => Err(e),
            (None, None) => Ok(Program::default()),
        }
    }
}

/// Prúd, ktorý vždy zlyhá – pre klienta bez siete (napr. WebAssembly).
#[derive(Debug, Clone, Copy, Default)]
pub struct BezSiete;

impl Prenos for BezSiete {
    fn posli(&mut self, _: &Url, _: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
        Err(Chyba::Siet(io::Error::from(io::ErrorKind::NotConnected).to_string()))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn bez_siete_a_zle_adresy() {
        let mut k = Klient::novy(Box::new(BezSiete));
        assert!(matches!(k.otvor("http://iptv.example/a.m3u"), Err(Chyba::Siet(_))));
        let e = k.otvor("ftp://jan:Tajne9@iptv.example/a").unwrap_err();
        assert!(matches!(e, Chyba::Adresa(_)) && !e.to_string().contains("Tajne9"), "{e}");
        assert!(!format!("{k:?}").contains("iptv"));
    }

    /// Telo, ktoré na konci zavolá upozornenie ako telo TLS bez close_notify (`KoniecBezCloseNotify::Prijat`).
    struct TeloBezCloseNotify(io::Cursor<Vec<u8>>, bool);

    impl Read for TeloBezCloseNotify {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(b)?;
            if n == 0 && !std::mem::replace(&mut self.1, true) {
                upozorni_bez_close_notify();
            }
            Ok(n)
        }
    }

    /// Prenos s jedným telom; `bez_close_notify` = telo skončí ako TLS bez close_notify. Zapisuje, ktorou cestou
    /// išla požiadavka (`z` = zoznam, `o` = prísne).
    struct PrenosTela {
        telo: Vec<u8>,
        bez_close_notify: bool,
        cesty: std::sync::Arc<std::sync::Mutex<String>>,
    }

    impl PrenosTela {
        fn odpoved(&self) -> Odpoved {
            let h = Hlavicka { stav: 200, dovod: "OK".into(), polia: Vec::new() };
            let c = io::Cursor::new(self.telo.clone());
            let telo: Box<dyn Read + Send> =
                if self.bez_close_notify { Box::new(TeloBezCloseNotify(c, false)) } else { Box::new(c) };
            Odpoved { hlavicka: h, telo }
        }
    }

    impl Prenos for PrenosTela {
        fn posli(&mut self, _: &Url, _: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
            self.cesty.lock().unwrap().push('o');
            Ok(self.odpoved())
        }
        fn posli_zoznam(&mut self, _: &Url, _: &[(&str, &str)]) -> Result<Odpoved, Chyba> {
            self.cesty.lock().unwrap().push('z');
            Ok(self.odpoved())
        }
    }

    fn klient(telo: &[u8], bez_close_notify: bool) -> (Klient, std::sync::Arc<std::sync::Mutex<String>>) {
        let cesty = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let p = PrenosTela { telo: telo.to_vec(), bez_close_notify, cesty: cesty.clone() };
        (Klient::novy(Box::new(p)), cesty)
    }

    /// H131 (nález H129 d2), H135 (nález H134 d2): M3U bez close_notify a bez koncového `\n` sa neodmietne celé –
    /// prijme sa po poslednú úplnú položku (#EXTINF + adresa), neúplný koniec (odrezaná adresa) sa zahodí
    /// s odchýlkou; zoznam ručne robený bez `\n` na konci tak príde (bez poslednej stanice). Predtým chyba siete.
    #[test]
    fn h135_m3u_bez_close_notify_po_poslednu_uplnu() {
        let cely =
            b"#EXTM3U\n#EXTINF:-1,Prva\nhttp://iptv.test/1.ts\n#EXTINF:-1,Druha\nhttp://iptv.test/2.ts\n";
        // odrezaná adresa poslednej stanice: prvá ostane, odrezaná nie
        let skrateny = &cely[..cely.len() - 6];
        let (mut k, _) = klient(skrateny, true);
        let z = k.nacitaj_m3u("http://iptv.test/a.m3u").expect("skrátený M3U bez close_notify");
        assert_eq!(
            z.stanice.iter().map(|s| s.adresa.as_str()).collect::<Vec<_>>(),
            ["http://iptv.test/1.ts"]
        );
        assert!(z.odchylky.iter().any(|o| o.contains("neúplný posledný riadok")), "{:?}", z.odchylky);
        // odrezané uprostred #EXTINF druhej stanice
        let (mut k, _) = klient(&cely[..cely.len() - 30], true);
        assert_eq!(k.nacitaj_m3u("http://iptv.test/a.m3u").unwrap().stanice.len(), 1);
        // úplné telo s `\n`: obe, bez odchýlky
        let (mut k, _) = klient(cely, true);
        let z = k.nacitaj_m3u("http://iptv.test/a.m3u").unwrap();
        assert_eq!(z.stanice.len(), 2);
        assert!(z.odchylky.is_empty(), "{:?}", z.odchylky);
        // riadne ukončené telo (close_notify, dĺžka tela) ako doteraz – aj posledná bez `\n`
        let (mut k, _) = klient(skrateny, false);
        assert_eq!(k.nacitaj_m3u("http://iptv.test/a.m3u").unwrap().stanice.len(), 2);
        // odrezanie: počty bajtov, prázdne a úplné telo bez zmeny
        let mut b = b"a\nbc".to_vec();
        assert_eq!(odrez_neuplny_koniec(&mut b), Some(2));
        assert_eq!(b, b"a\n");
        let mut b = b"abc".to_vec();
        assert_eq!((odrez_neuplny_koniec(&mut b), b.len()), (Some(3), 0));
        let mut b = b"a\n".to_vec();
        assert_eq!((odrez_neuplny_koniec(&mut b), b.len()), (None, 2));
        assert_eq!(odrez_neuplny_koniec(&mut Vec::new()), None);
        let r = riadok_odrezany_koniec(6, 1);
        assert!(
            r.starts_with("IPTV_UPOZORNENIE zoznam M3U") && r.ends_with("(6 B) vynechaný, staníc 1"),
            "{r}"
        );
    }

    /// H135 (nález H134 d1): `stanice` zdroja M3U nesie príznak tela bez close_notify (pamäť staníc podľa neho).
    #[test]
    fn h135_stanice_m3u_priznak_bez_close_notify() {
        let cely = b"#EXTM3U\n#EXTINF:-1,Prva\nhttp://iptv.test/1.ts\n";
        let zdroj = ZdrojIptv {
            id: "z1".into(),
            menovka: "Skúška".into(),
            zdroj: Zdroj::M3u { adresa: "http://iptv.test/a.m3u".into(), epg: None },
        };
        let (mut k, _) = klient(cely, true);
        let z = k.stanice(&zdroj).unwrap();
        assert!(z.bez_close_notify);
        assert_eq!(z.stanice.len(), 1);
        let (mut k, _) = klient(cely, false);
        assert!(!k.stanice(&zdroj).unwrap().bez_close_notify);
    }

    /// H131 (nález H129 d2): zoznamy (M3U, JSON Xtream, XMLTV) cez `posli_zoznam`, ostatné (logá, plagáty –
    /// `otvor`) prísne cez `posli`.
    #[test]
    fn h131_zoznamy_a_obrazky_inou_cestou() {
        let (mut k, cesty) = klient(b"#EXTM3U\n#EXTINF:-1,A\nhttp://iptv.test/1.ts\n", false);
        k.nacitaj_m3u("http://iptv.test/a.m3u").unwrap();
        k.otvor("http://iptv.test/logo.png").unwrap();
        assert_eq!(cesty.lock().unwrap().as_str(), "zo");
        let (mut k, cesty) = klient(b"[]", false);
        let p = PrihlasenieXtream { server: "http://iptv.test".into(), meno: "m".into(), heslo: "h".into() };
        k.xtream_kategorie(&p, DruhObsahu::Filmy).unwrap();
        let _ = k.program("http://iptv.test/epg.xml", &FiltrProgramu::okolo(0));
        assert_eq!(cesty.lock().unwrap().as_str(), "zz");
    }

    /// H131 (nález H129 d2): upozornenie bez close_notify – prvé raz, potom len pri 10., 100. … (počítadlo).
    #[test]
    fn h131_upozornenie_raz_s_pocitadlom() {
        let riadky: Vec<u64> = (1..=1000).filter(|&n| riadok_bez_close_notify(n).is_some()).collect();
        assert_eq!(riadky, vec![1, 10, 100, 1000]);
        assert!(riadok_bez_close_notify(10).unwrap().ends_with("pocet=10"));
        let _ = riadok_bez_close_notify(u64::MAX);
    }
}
