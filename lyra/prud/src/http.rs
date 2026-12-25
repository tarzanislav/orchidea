//! **Klient HTTP** pre prehrávanie zo siete: vlastné HTTP/1.1 a pri `https://` TLS 1.3 s overením servera
//! (`orchidea-siet`). Presmerovania 301, 302, 303, 307 a 308 sa nasledujú (najviac 5).
//!
//! H54: požiadavky idú cez **bazén trvalých spojení** procesu (`orchidea_siet::bazen`) – segmenty HLS a obnova
//! živého zoznamu na tom istom spojení (bez novej výmeny TLS). Spojenie sa vráti len po celom prečítanom tele;
//! súvislé čítanie súboru po rozsahoch a živý prúd ho držia, kým ich niekto nezahodí – potom sa zavrie.
//!
//! - [`OtvaracHttp`] – požiadavky od pozície na jeden súbor pre [`crate::rozsah::ZdrojRozsahu`],
//! - [`KlientHttp`] – celé zdroje (zoznamy a segmenty HLS) pre [`crate::hls`].
//!
//! H52: zoznam alebo segment HLS ([`Stahovac::stiahni`]) sa po **dočasnej** chybe (preklad mena, spojenie
//! odmietnuté alebo prerušené, čas vypršal, stav 408, 429, 5xx) zopakuje s odstupom 0,5 s, 1 s, 2 s, 4 s
//! ([`KlientHttp::opakovani`], [`KlientHttp::prvy_odstup`]) – krátky výpadok siete neukončí prehrávanie. Trvalé
//! chyby (meno neexistuje, certifikát, 4xx) idú von hneď. Živý prúd ([`KlientHttp::otvor_prud`]) a súbor po
//! rozsahoch ([`OtvaracHttp`]) majú opakovanie vo svojej vrstve (`zivy`, `rozsah`) – tu jeden pokus.
//!
//! H104: živý samostatný zvuk HLS sťahuje bez opakovania ([`Stahovac::stiahni_raz`] – opakuje obnova v `hls`);
//! vo vlákne „lyra-prud“ sa po Stop alebo prepnutí stanice už neopakuje ani nečaká (`vlakno::zastavene`).
//! H106: v zastavenom vlákne („lyra-prud“ aj „lyra-zvuk“) sa zdroj HLS už nežiada vôbec.
//!
//! **H395:** telo odpovede ohraničuje `orchidea-siet` podľa RFC 9112 §6.3 – `Content-Length`, po kúskoch
//! (`Transfer-Encoding: chunked`, §7.1: rozšírenia kúskov a záverečné polia sa zahodia, predčasný koniec = chyba
//! `UnexpectedEof`) aj do zatvorenia spojenia (HTTP/1.0 alebo 1.1 bez dĺžky; spojenie sa potom do bazéna nevráti).
//! Či telo išlo po kúskoch, nesie [`OdpovedRozsahu::po_kuskoch`] (denník `chunked=ano`).
//!
//! **H446, A Fable 206 – odpoveď 206 Partial Content na zdroj HLS** ([`Stahovac::stiahni`]; X96 25. 12.: server
//! poskytovateľa IPTV dáva segmenty zvuku fMP4 so stavom 206 aj na `GET` bez poľa `Range`). Odpoveď 206 sa opisuje
//! sama (RFC 9110 §15.3.7: klient podľa `Content-Type` a `Content-Range` zistí, ktorý úsek dostal a či treba ďalšie
//! požiadavky) – [`KlientHttp`] ju preto číta podľa `Content-Range` (§14.4), nie podľa toho, či `Range` poslal:
//! celý zdroj od bajtu 0 = telo ako pri 200; **len začiatok** (`bytes 0-k/n`, k + 1 < n) = zvyšok sa dočíta ďalšími
//! požiadavkami s `Range` ([`Docitanie`]); pole chýba = telo tak, ako prišlo; úsek, v ktorom žiadaný prvý bajt nie
//! je, je chyba (na požiadavku bez `Range` sa prijme tak, ako prišiel – server skladá odpoveď z väčšieho súboru
//! a hlási jeho rozsah). Počty takých odpovedí: [`pocty_206`] (riadok záznamu v [`crate::hls`]).
//!
//! **H448 – „virtuálny súbor“** (\[F\] X96 25. 12., obraz 95cba41: `… server odpovedal 206 s iným úsekom (od 0 po
//! 902 namiesto od 903)`): server dá celé telo adresy so stavom 206 a `Content-Range: bytes 0-(n−1)/<väčší celok>`
//! a `Range` ignoruje. Malé telo, ktoré je celou postupnosťou boxov MP4 ([`cele_boxy_mp4`]), sa prijme hneď; inak
//! keď prvé dočítanie dostane úsek končiaci pred žiadaným bajtom (alebo 200 s tou istou dĺžkou), stiahnuté telo je
//! celý zdroj ([`Docitanie`]). Počty `obsah` a `ignoruje` v [`Pocty206`].
//!
//! Adresa (pri S3 podpísaná, s menom servera) sa nikde nevypíše – `Debug` ani chyby ju neobsahujú.

use std::io::Read;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_siet::bazen::{self, Bazen};
use orchidea_siet::http::{self, Url};
use orchidea_siet::tls::Overovac;

use crate::hls::Stahovac;
use crate::rozsah::{OdpovedRozsahu, Otvarac, odmietnuta, rozober_rozsah};

/// Preklad mena servera na adresy (systém alebo vlastné DNS správcu systému).
pub type Prekladac = Box<dyn FnMut(&str) -> Result<Vec<IpAddr>, http::Chyba> + Send>;

/// Najviac nasledovaných presmerovaní.
const NAJVIAC_PRESMEROVANI: usize = 5;
/// H54: najväčší zvyšok tela presmerovania, ktorý sa dočíta, aby spojenie ostalo v bazéne.
const ZVYSOK_PRESMEROVANIA: u64 = 64 << 10;

/// Chyba siete bez adresy a mena servera (podpísaná adresa S3 nesmie do záznamov ani do zberača).
fn chyba_siete(e: http::Chyba) -> Chyba {
    let t = match e {
        http::Chyba::ZlaAdresa(_) => "neplatná adresa".to_string(),
        http::Chyba::Zabezpecene(_) => "zabezpečené spojenie (HTTPS) sa nesmie znížiť ani obísť".to_string(),
        http::Chyba::Preklad(_) => "preklad mena servera zlyhal".to_string(),
        http::Chyba::Tls(orchidea_siet::tls::Chyba::Overenie(_)) => {
            "server sa neoveril (certifikát)".to_string()
        }
        e => e.to_string(),
    };
    Chyba::VstupVystup(format!("sieť: {t}"))
}

/// Spoločné nastavenie požiadaviek: polia hlavičky, čakanie, overenie servera, preklad mien.
pub struct KlientHttp {
    hlavicky: Vec<(String, String)>,
    /// najdlhšie čakanie na spojenie (TCP, výmena TLS)
    pub cakanie: Duration,
    /// najdlhšia nečinnosť pri čítaní (žiadny bajt)
    pub necinnost: Duration,
    /// H52: koľkokrát zopakovať stiahnutie zoznamu alebo segmentu HLS po dočasnej chybe
    pub opakovani: u32,
    /// H52: odstup pred prvým opakovaním (ďalšie dvojnásobné, najviac 8-násobok)
    pub prvy_odstup: Duration,
    overenie: Option<Arc<dyn Overovac + Send + Sync>>,
    /// spoločný s kópiami klienta pre dočítanie tela po častiach ([`KlientHttp::kopia`])
    preloz: Arc<Mutex<Prekladac>>,
    /// H54: bazén trvalých spojení (predvolený spoločný bazén procesu)
    bazen: &'static Bazen,
}

impl std::fmt::Debug for KlientHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "KlientHttp({} polí, spojenie {:?}, nečinnosť {:?}, opakovaní {}, overenie {})",
            self.hlavicky.len(),
            self.cakanie,
            self.necinnost,
            self.opakovani,
            self.overenie.is_some()
        )
    }
}

impl KlientHttp {
    /// `overenie` – overenie servera pre `https://` (`orchidea_siet::x509::Overenie::mozilla` s časom zo siete
    /// alebo vlastná autorita domácej siete); `None` = len `http://` (`https://` skončí chybou, nikdy sa nepošle
    /// bez overenia).
    pub fn novy(overenie: Option<Arc<dyn Overovac + Send + Sync>>) -> KlientHttp {
        KlientHttp {
            hlavicky: Vec::new(),
            cakanie: Duration::from_secs(10),
            necinnost: Duration::from_secs(20),
            opakovani: 4,
            prvy_odstup: Duration::from_millis(500),
            overenie,
            preloz: Arc::new(Mutex::new(Box::new(|m: &str| {
                http::preloz_systemom(m).map_err(http::Chyba::Spojenie)
            }))),
            bazen: bazen::spolocny(),
        }
    }

    /// H54: iný bazén spojení (skúšky – vlastné počty).
    pub fn s_bazenom(self, bazen: &'static Bazen) -> KlientHttp {
        KlientHttp { bazen, ..self }
    }

    /// Ďalšie polia hlavičky (napr. `User-Agent`, voľby prehrávača `http-header-fields`).
    pub fn s_hlavickami(mut self, hlavicky: Vec<(String, String)>) -> KlientHttp {
        self.hlavicky = hlavicky;
        self
    }

    /// Iný prekladač mien.
    pub fn s_prekladom(self, preloz: Prekladac) -> KlientHttp {
        KlientHttp { preloz: Arc::new(Mutex::new(preloz)), ..self }
    }

    /// **A Fable 206:** klient s tým istým nastavením (polia hlavičky, čakania, overenie, prekladač, bazén) pre telo,
    /// ktoré si zvyšok zdroja dočíta samo ([`Docitanie`]).
    fn kopia(&self) -> KlientHttp {
        KlientHttp {
            hlavicky: self.hlavicky.clone(),
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            opakovani: self.opakovani,
            prvy_odstup: self.prvy_odstup,
            overenie: self.overenie.clone(),
            preloz: self.preloz.clone(),
            bazen: self.bazen,
        }
    }

    /// Požiadavka GET s poliami navyše; presmerovania sa nasledujú.
    fn ziadaj(&self, url: &Url, navyse: &[(&str, &str)]) -> Vysledok<bazen::Odpoved> {
        self.ziadaj_http(url, navyse).map(|(o, _)| o).map_err(chyba_siete)
    }

    /// Ako [`KlientHttp::ziadaj`], ale chyba ostane chybou siete (druh pre opakovanie, H52). H171: aj adresa, z ktorej
    /// odpoveď naozaj prišla (po presmerovaniach) – základ relatívnych adries zoznamu HLS.
    fn ziadaj_http(&self, url: &Url, navyse: &[(&str, &str)]) -> Result<(bazen::Odpoved, Url), http::Chyba> {
        let mut polia: Vec<(&str, &str)> =
            self.hlavicky.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        polia.extend_from_slice(navyse);
        let n = http::Nastavenie {
            cakanie: self.cakanie,
            necinnost: self.necinnost,
            presmerovani: 0,
            overenie: self.overenie.as_deref().map(|o| o as &dyn Overovac),
        };
        let mut url = url.clone();
        // prekladač sa zamkne len na preklad (nie na čakanie na odpoveď)
        let mut preloz = |m: &str| (*self.preloz.lock().unwrap_or_else(|e| e.into_inner()))(m);
        for _ in 0..=NAJVIAC_PRESMEROVANI {
            // H54: GET z bazéna (živé nečinné spojenie, inak nové); preklad a výmena TLS len pri novom
            let mut o = bazen::ziadaj(self.bazen, http::Metoda::Get, &url, &polia, None, &mut preloz, &n)?;
            if matches!(o.hlavicka.stav, 301 | 302 | 303 | 307 | 308)
                && let Some(kam) = o.hlavicka.pole("location")
            {
                let novy = url.spoj(kam)?;
                // H115: na iný pôvod bez Authorization, Proxy-Authorization a Cookie (http-header-fields)
                http::polia_po_presmerovani(&mut polia, &url, &novy);
                url = novy;
                o.telo.zahod_zvysok(ZVYSOK_PRESMEROVANIA);
                continue;
            }
            return Ok((o, url));
        }
        Err(http::Chyba::PrilisVelaPresmerovani)
    }

    /// H52: požiadavka GET s opakovaním po dočasnej chybe siete alebo prechodnom stave servera (408, 429, 5xx) –
    /// najviac `opakovani`-krát ([`KlientHttp::opakovani`]; H104: 0 = jeden pokus pre živý samostatný zvuk),
    /// odstup od [`KlientHttp::prvy_odstup`] dvojnásobne (0,5 s, 1 s, 2 s, 4 s). Chladne: medzi pokusmi vlákno spí.
    /// H104: vo vlákne „lyra-prud“ po Stop alebo prepnutí stanice ([`crate::vlakno::zastavene`]) ďalší pokus nie je.
    fn ziadaj_s_opakovanim(
        &self,
        url: &Url,
        navyse: &[(&str, &str)],
        opakovani: u32,
    ) -> Vysledok<(bazen::Odpoved, Url)> {
        let mut odstup = self.prvy_odstup;
        let mut pokus = 0;
        loop {
            let chyba = match self.ziadaj_http(url, navyse) {
                Ok((o, _)) if prechodna(o.hlavicka.stav) => {
                    Chyba::VstupVystup(format!("sieť: server odpovedal {}", o.hlavicka.stav))
                }
                Ok(x) => return Ok(x),
                Err(e) if orchidea_siet::odolnost::docasna_chyba_http(&e) => chyba_siete(e),
                Err(e) => return Err(chyba_siete(e)),
            };
            if pokus >= opakovani || crate::vlakno::zastavene() {
                return Err(chyba);
            }
            pokus += 1;
            orchidea_siet::odolnost::zapocitaj_opakovanie();
            if !crate::vlakno::spi(odstup) {
                return Err(chyba);
            }
            odstup = (odstup * 2).min(self.prvy_odstup * 8);
        }
    }
}

/// Prechodný stav servera – oplatí sa zopakovať (RFC 9110 15.5.9 408, RFC 6585 4 429, 15.6 5xx).
fn prechodna(stav: u16) -> bool {
    matches!(stav, 408 | 429) || (500..600).contains(&stav)
}

impl KlientHttp {
    /// Živý prúd (I2): `GET` s poliami navyše (napr. `Icy-MetaData: 1`), presmerovania sa nasledujú; vráti
    /// hlavičku odpovede (`icy-metaint` …) a telo bez dĺžky. Iný stav ako 2xx = chyba (bez adresy).
    pub fn otvor_prud(
        &self,
        adresa: &str,
        navyse: &[(&str, &str)],
    ) -> Vysledok<(http::Hlavicka, Box<dyn Read + Send>)> {
        let url = Url::rozober(adresa.trim()).map_err(chyba_siete)?;
        let o = self.ziadaj(&url, navyse)?;
        match o.hlavicka.stav {
            200..=299 => Ok((o.hlavicka, Box::new(o.telo))),
            s if odmietnuta(s) => Err(Chyba::VstupVystup(format!("sieť: server adresu odmietol ({s})"))),
            s => Err(Chyba::VstupVystup(format!("sieť: server odpovedal {s}"))),
        }
    }
}

/// Silná značka verzie z poľa `ETag` (slabú `W/"…"` nemožno použiť v `If-Range`, RFC 9110 §13.1.5).
fn silna_znacka(h: &http::Hlavicka) -> Option<String> {
    let z = h.pole("etag")?.trim();
    (z.starts_with('"') && z.len() >= 2 && z.ends_with('"')).then(|| z.to_string())
}

impl Stahovac for KlientHttp {
    fn stiahni(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.stiahni_s(adresa, rozsah, self.opakovani).map(|(t, _)| t)
    }

    fn stiahni_raz(&self, adresa: &str, rozsah: Option<(u64, u64)>) -> Vysledok<Box<dyn Read + Send>> {
        self.stiahni_s(adresa, rozsah, 0).map(|(t, _)| t)
    }

    /// H171: adresa po presmerovaniach (`None` = bez presmerovania) – nikdy do záznamu (môže niesť token).
    fn stiahni_s_adresou(
        &self,
        adresa: &str,
        rozsah: Option<(u64, u64)>,
        raz: bool,
    ) -> Vysledok<(Box<dyn Read + Send>, Option<String>)> {
        self.stiahni_s(adresa, rozsah, if raz { 0 } else { self.opakovani })
    }
}

impl KlientHttp {
    /// GET zdroja HLS s najviac `opakovani` opakovaniami po dočasnej chybe; H171: aj adresa po presmerovaniach
    /// (`None` = tá istá).
    fn stiahni_s(
        &self,
        adresa: &str,
        rozsah: Option<(u64, u64)>,
        opakovani: u32,
    ) -> Vysledok<(Box<dyn Read + Send>, Option<String>)> {
        // H106: vo vlákne po Stop (aj vlákno zvuku po výmene) už žiadna požiadavka
        if crate::vlakno::zastavene() {
            return Err(Chyba::VstupVystup("sieť: prehrávanie zastavené".into()));
        }
        let url = Url::rozober(adresa.trim()).map_err(chyba_siete)?;
        // EXT-X-BYTERANGE: (dĺžka, posun) → bajty posun až posun + dĺžka − 1
        let rozsah = rozsah.filter(|(d, _)| *d > 0);
        let r = rozsah.map(|(d, p)| format!("bytes={p}-{}", p.saturating_add(d - 1)));
        let polia: Vec<(&str, &str)> = r.as_deref().map(|r| ("Range", r)).into_iter().collect();
        let (o, kde) = self.ziadaj_s_opakovanim(&url, &polia, opakovani)?;
        let kde = (kde != url).then(|| kde.to_string());
        let telo: Box<dyn Read + Send> = match (o.hlavicka.stav, rozsah) {
            (200, None) => Box::new(o.telo),
            // server nečíta od pozície: preskočiť začiatok a vziať len úsek (telo kratšie ako začiatok úseku = prázdny
            // úsek, ako doteraz)
            (200, Some((d, p))) => {
                let mut telo = o.telo;
                std::io::copy(&mut (&mut telo).take(p), &mut std::io::sink())
                    .map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
                Box::new(telo.take(d))
            }
            // H446, A Fable 206: úsek – čo nesie, povie `Content-Range` (aj keď sa `Range` nežiadal)
            (206, _) => self.telo_206(o, &url, rozsah, opakovani)?,
            (s, _) if odmietnuta(s) => {
                return Err(Chyba::VstupVystup(format!(
                    "sieť: server adresu odmietol ({s}) – podpísaná adresa vypršala, treba nový plán"
                )));
            }
            (s, _) => return Err(Chyba::VstupVystup(format!("sieť: server odpovedal {s}"))),
        };
        Ok((telo, kde))
    }

    /// **H446, A Fable 206 – telo odpovede 206 Partial Content** na zdroj HLS (zoznam, kľúč, inicializácia, segment).
    ///
    /// \[F\] X96 25. 12.: `HLS: zvukové vydanie i/4 sa neotvorilo (segmenty fmp4): … server odpovedal 206` – server
    /// poskytovateľa IPTV dal 206 na `GET` bez poľa `Range` a klient to bral ako chybu (film bez zvuku). RFC 9110
    /// §15.3.7 definuje 206 len ako odpoveď na požiadavku s `Range`, ale odpoveď sa opisuje sama: klient musí podľa
    /// `Content-Type` a `Content-Range` (§14.4) zistiť, ktorý úsek dostal a či treba ďalšie požiadavky. Podľa toho:
    ///
    /// - `Content-Range` chýba alebo sa nedá prečítať → telo tak, ako prišlo (pri žiadanom úseku najviac jeho dĺžka);
    /// - úsek od žiadaného prvého bajtu (bez `Range` od 0) po koniec toho, čo treba → telo ako pri 200;
    /// - úsek začína skôr (server `Range` rozšíril alebo poslal celý zdroj so stavom 206) → začiatok sa preskočí;
    /// - úsek **končí skôr**, ako treba (`bytes 0-k/n`, k + 1 < n – server dáva zdroj po častiach) → [`Docitanie`]
    ///   dočíta zvyšok ďalšími požiadavkami s `Range` (predtým sa začiatok bral ako celé telo: skrátený segment,
    ///   poškodený zvuk);
    /// - bez `Range` a úsek nezačína bajtom 0 → telo tak, ako prišlo (server skladá odpoveď z väčšieho súboru
    ///   a hlási jeho rozsah; iné telo pre túto adresu nemá – bežné prehrávače ho hrajú);
    /// - s `Range` a žiadaný prvý bajt v úseku nie je, alebo viac úsekov v jednom tele (`multipart/byteranges`,
    ///   §14.6 – nežiadalo sa) → chyba.
    fn telo_206(
        &self,
        o: bazen::Odpoved,
        url: &Url,
        rozsah: Option<(u64, u64)>,
        opakovani: u32,
    ) -> Vysledok<Box<dyn Read + Send>> {
        let h = &o.hlavicka;
        let viac_usekov = h.pole("content-type").is_some_and(|t| {
            t.trim_start().get(..20).is_some_and(|z| z.eq_ignore_ascii_case("multipart/byteranges"))
        });
        if viac_usekov {
            return Err(Chyba::VstupVystup(
                "sieť: server odpovedal 206 s viacerými úsekmi v jednom tele".into(),
            ));
        }
        let usek = h.pole("content-range").and_then(rozober_rozsah);
        // čo treba: prvý bajt a bajt za posledným (`None` = po koniec zdroja)
        let (od, po) = match rozsah {
            Some((d, p)) => (p, Some(p.saturating_add(d))),
            None => (0, None),
        };
        let bez_range = rozsah.is_none();
        let Some(u) = usek else {
            if bez_range {
                zapocitaj_206(|p| p.bez_pola += 1);
            }
            return Ok(match rozsah {
                Some((d, _)) => Box::new(o.telo.take(d)),
                None => Box::new(o.telo),
            });
        };
        if bez_range && u.od > 0 {
            zapocitaj_206(|p| p.od_ineho += 1);
            return Ok(Box::new(o.telo));
        }
        if u.od > od || u.po < od {
            return Err(Chyba::VstupVystup(format!(
                "sieť: server odpovedal 206 s iným úsekom (od {} po {} namiesto od {od})",
                u.od, u.po
            )));
        }
        // koniec toho, čo treba (bajt za posledným): žiadaný koniec, najviac koniec zdroja
        let koniec = match (po, u.celkom) {
            (Some(p), Some(c)) => Some(p.min(c)),
            (Some(p), None) => Some(p),
            (None, c) => c,
        };
        let koniec_casti = u.po.saturating_add(1);
        let mut telo = o.telo;
        let po_kuskoch = telo.ramec() == http::Ramec::Kusy;
        if u.od < od {
            preskoc(&mut telo, od - u.od).map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
        }
        match koniec {
            Some(k) if koniec_casti < k => {
                // H448: malé telo od bajtu 0 bez `Range` – je to celý zdroj („virtuálny súbor“)?
                let mut telo: Box<dyn Read + Send> = Box::new(telo);
                let mut po_kuskoch = po_kuskoch;
                if bez_range && u.od == 0 && koniec_casti <= NAJVIAC_NAHLAD {
                    let (nahlad, chyba) = nacitaj_nahlad(&mut telo, koniec_casti);
                    if chyba.is_none() && nahlad.len() as u64 == koniec_casti && cele_boxy_mp4(&nahlad) {
                        zapocitaj_206(|p| p.obsah += 1);
                        return Ok(Box::new(std::io::Cursor::new(nahlad)));
                    }
                    // telo je celé v pamäti (spojenie sa už vrátilo do bazéna); chyba čítania príde po prečítaných
                    // bajtoch, ako by prišla z tela
                    telo = Box::new(std::io::Cursor::new(nahlad).chain(ChybaCitania(chyba)));
                    po_kuskoch = false;
                }
                if bez_range {
                    zapocitaj_206(|p| p.casti += 1);
                }
                Ok(Box::new(Docitanie {
                    klient: KlientHttp { opakovani, ..self.kopia() },
                    url: url.clone(),
                    telo: Some(telo),
                    po_kuskoch,
                    poz: od,
                    koniec_casti,
                    koniec: k,
                    celkom: u.celkom,
                    casti: 0,
                }))
            }
            _ => {
                if bez_range {
                    zapocitaj_206(|p| p.cele += 1);
                }
                Ok(match po {
                    // žiadaný úsek: najviac jeho dĺžka (server smie poslať aj viac)
                    Some(p) => Box::new(telo.take(p - od)),
                    None => Box::new(telo),
                })
            }
        }
    }
}

/// **H448:** najdlhší prvý úsek 206 bez `Range`, ktorý sa pred dočítaním prečíta do pamäti a posúdi
/// ([`cele_boxy_mp4`]) – inicializácia fMP4 má stovky bajtov až desiatky kB, segment zvuku desiatky až stovky kB.
const NAJVIAC_NAHLAD: u64 = 1 << 20;

/// **H448:** prečíta telo (najviac `n` + 1 bajtov – telo po kúskoch tak dočíta aj záverečný kúsok a spojenie sa
/// vráti do bazéna). Chyba čítania sa vráti zvlášť s tým, čo prišlo pred ňou.
fn nacitaj_nahlad(telo: &mut dyn Read, n: u64) -> (Vec<u8>, Option<std::io::Error>) {
    let mut v = Vec::with_capacity(usize::try_from(n).unwrap_or(0));
    let mut t = telo.take(n.saturating_add(1));
    let mut kus = [0u8; 16 << 10];
    loop {
        match t.read(&mut kus) {
            Ok(0) => return (v, None),
            Ok(k) => v.extend_from_slice(&kus[..k]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return (v, Some(e)),
        }
    }
}

/// **H448:** čitateľ, ktorý vráti jednu chybu (odloženú chybu čítania tela – [`nacitaj_nahlad`]), inak koniec.
struct ChybaCitania(Option<std::io::Error>);

impl Read for ChybaCitania {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        match self.0.take() {
            Some(e) => Err(e),
            None => Ok(0),
        }
    }
}

/// **H448 – telo je celá postupnosť boxov ISO BMFF na najvyššej úrovni** (ISO/IEC 14496-12 §4.2): prvý box
/// `ftyp`, `styp`, `moof`, `sidx` alebo `moov`; každá veľkosť ≥ 8 (≥ 16 pri 64-bitovej, `size` = 1); `size` = 0
/// („po koniec súboru“) len pri poslednom boxe; veľkosti presne pokrývajú celé telo.
///
/// \[F\] X96 25. 12. (obraz 95cba41): server IPTV dal inicializáciu zvukového vydania (903 a 862 B – `ftyp` + `moov`)
/// so stavom 206 a `Content-Range: bytes 0-902/<väčší celok>` a na dočítanie s `Range: bytes=903-…` poslal znova
/// `0-902` – telo bolo celý zdroj tejto adresy, celok v `Content-Range` patrí väčšiemu súboru. Začiatok zdroja,
/// ktorý server naozaj dáva po častiach, sa s hranicou boxu zhoduje len náhodou (časti majú pevnú dĺžku).
/// MPEG-TS sa takto neposudzuje: každý začiatok segmentu TS rezaný po 188 B by vyzeral ako celý (skrátený segment
/// by prešiel potichu) – tam pomôže až [`Docitanie`] (server `Range` ignoruje).
fn cele_boxy_mp4(d: &[u8]) -> bool {
    const PRVE: [&[u8; 4]; 5] = [b"ftyp", b"styp", b"moof", b"sidx", b"moov"];
    if d.len() < 8 || !PRVE.iter().any(|t| d[4..8] == t[..]) {
        return false;
    }
    let mut i = 0usize;
    while i < d.len() {
        let Some(h) = d.get(i..i + 8) else { return false };
        let typ = &h[4..8];
        if !typ.iter().all(|x| x.is_ascii_alphanumeric() || *x == b' ') {
            return false;
        }
        let v = u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
        let velkost = match v {
            0 => (d.len() - i) as u64,
            1 => match d.get(i + 8..i + 16) {
                Some(b) => {
                    let mut x = [0u8; 8];
                    x.copy_from_slice(b);
                    let x = u64::from_be_bytes(x);
                    if x < 16 {
                        return false;
                    }
                    x
                }
                None => return false,
            },
            v if v < 8 => return false,
            v => v,
        };
        let Some(dalsi) = (i as u64).checked_add(velkost) else { return false };
        if dalsi > d.len() as u64 {
            return false;
        }
        i = dalsi as usize;
    }
    true
}

/// Preskočí `n` bajtov tela (menej = telo skončilo skôr – chyba `UnexpectedEof`).
fn preskoc(telo: &mut dyn Read, n: u64) -> std::io::Result<()> {
    let k = std::io::copy(&mut telo.take(n), &mut std::io::sink())?;
    if k == n {
        Ok(())
    } else {
        Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "telo je kratšie ako žiadaný začiatok úseku",
        ))
    }
}

/// **A Fable 206:** počty odpovedí 206 na požiadavky zdrojov HLS **bez poľa `Range`** v tomto vlákne (od jeho
/// štartu) – [`pocty_206`]. Len čísla; z rozdielu pred otvorením a po ňom píše [`crate::hls`] riadok záznamu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pocty206 {
    /// celý zdroj (`Content-Range` od bajtu 0 po koniec, alebo celková dĺžka `*`)
    pub cele: u64,
    /// odpoveď bez poľa `Content-Range` (alebo s nečitateľným) – telo tak, ako prišlo
    pub bez_pola: u64,
    /// len začiatok zdroja – zvyšok sa dočítava ďalšími požiadavkami s `Range`
    pub casti: u64,
    /// úsek, ktorý nezačína bajtom 0 – telo tak, ako prišlo
    pub od_ineho: u64,
    /// ďalšie požiadavky s `Range` na dočítanie zvyšku (aj pri žiadanom úseku `EXT-X-BYTERANGE`)
    pub docitani: u64,
    /// H448: len začiatok podľa `Content-Range`, ale telo je celá postupnosť boxov MP4 – prijaté ako celý zdroj
    /// bez dočítania ([`cele_boxy_mp4`])
    pub obsah: u64,
    /// H448: dočítanie dostalo znova začiatok (server `Range` ignoruje) – stiahnuté telo je celý zdroj
    pub ignoruje: u64,
}

impl Pocty206 {
    /// Odpovedí 206 bez `Range` spolu.
    pub fn spolu(&self) -> u64 {
        self.cele + self.bez_pola + self.casti + self.od_ineho + self.obsah
    }

    /// Rozdiel od skoršieho stavu `zaciatok`.
    pub fn od(&self, zaciatok: &Pocty206) -> Pocty206 {
        Pocty206 {
            cele: self.cele.saturating_sub(zaciatok.cele),
            bez_pola: self.bez_pola.saturating_sub(zaciatok.bez_pola),
            casti: self.casti.saturating_sub(zaciatok.casti),
            od_ineho: self.od_ineho.saturating_sub(zaciatok.od_ineho),
            docitani: self.docitani.saturating_sub(zaciatok.docitani),
            obsah: self.obsah.saturating_sub(zaciatok.obsah),
            ignoruje: self.ignoruje.saturating_sub(zaciatok.ignoruje),
        }
    }
}

thread_local! {
    static POCTY_206: std::cell::Cell<Pocty206> = const {
        std::cell::Cell::new(Pocty206 {
            cele: 0,
            bez_pola: 0,
            casti: 0,
            od_ineho: 0,
            docitani: 0,
            obsah: 0,
            ignoruje: 0,
        })
    };
}

/// **A Fable 206:** počty odpovedí 206 na požiadavky bez `Range` v tomto vlákne ([`Pocty206`]).
pub fn pocty_206() -> Pocty206 {
    POCTY_206.with(|p| p.get())
}

fn zapocitaj_206(f: impl FnOnce(&mut Pocty206)) {
    POCTY_206.with(|p| {
        let mut v = p.get();
        f(&mut v);
        p.set(v);
    });
}

/// **A Fable 206:** najviac ďalších požiadaviek na jeden zdroj, ktorý server dáva po častiach (segment 40 MB po
/// 64 kB = 640) – server, ktorý dáva po pár bajtoch, sa nečíta donekonečna.
const NAJVIAC_CASTI: u32 = 16_384;

/// **A Fable 206 – telo zdroja, ktorý server dal len sčasti** (206 s `Content-Range: bytes a-k/n`, kde k + 1 je
/// menej, ako treba – napr. server s najväčšou dĺžkou jednej odpovede). Keď časť skončí, vyžiada si ďalšiu
/// (`Range: bytes=<poloha>-<koniec>`, RFC 9110 §14.2) z tej istej adresy, kým nemá všetko – čitateľ dostane bajty
/// zdroja bez medzery, ako pri odpovedi 200.
///
/// Ďalšia odpoveď: 206 s úsekom, v ktorom poloha je (začiatok pred ňou sa preskočí; celková dĺžka sa nesmie zmeniť),
/// 206 bez `Content-Range` (berie sa ako žiadaný úsek), 200 (server `Range` nevzal – preskočí sa, čo už prešlo), 416
/// (za koncom zdroja – koniec). Iné je chyba. Každá požiadavka má opakovanie klienta po dočasnej chybe (H52); po Stop
/// ([`crate::vlakno::zastavene`]) sa už nežiada. Časť kratšia, ako server ohlásil = `UnexpectedEof` (prerušené telo
/// – segment HLS sa stiahne znova, `hls::TeloSegmentu`).
struct Docitanie {
    klient: KlientHttp,
    /// adresa zdroja (pôvodná – presmerovanie sa nasleduje znova; nikdy do výpisu)
    url: Url,
    /// práve čítaná časť
    telo: Option<Box<dyn Read + Send>>,
    /// telo práve čítanej časti ide po kúskoch (RFC 9112 §7.1) – za údajmi má ešte záverečný kúsok
    po_kuskoch: bool,
    /// poloha ďalšieho bajtu v zdroji
    poz: u64,
    /// koniec práve čítanej časti (bajt za posledným)
    koniec_casti: u64,
    /// koniec toho, čo treba (bajt za posledným)
    koniec: u64,
    /// celková dĺžka zdroja z prvej odpovede (`None` = `*`)
    celkom: Option<u64>,
    /// ďalších požiadaviek doteraz
    casti: u32,
}

impl std::fmt::Debug for Docitanie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Docitanie({} z {} B, ďalších požiadaviek {})", self.poz, self.koniec, self.casti)
    }
}

/// Konečná chyba dočítania (opakovanie by dopadlo rovnako – `InvalidData` volajúci neopakuje).
fn chyba_docitania(t: String) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, t)
}

impl Docitanie {
    /// Zahodí dočítanú časť. Telo po kúskoch má za údajmi ešte záverečný kúsok – prečíta sa, aby sa spojenie vrátilo
    /// do bazéna (telo s dĺžkou je už celé; H54: neprečítané telo spojenie zavrie).
    fn zavri_cast(&mut self) {
        if let Some(mut t) = self.telo.take()
            && self.po_kuskoch
        {
            let _ = t.read(&mut [0u8; 1]);
        }
    }

    /// Vyžiada ďalšiu časť od [`Docitanie::poz`].
    fn dalsia_cast(&mut self) -> std::io::Result<()> {
        if crate::vlakno::zastavene() {
            return Err(chyba_docitania("sieť: prehrávanie zastavené".into()));
        }
        if self.casti >= NAJVIAC_CASTI {
            return Err(chyba_docitania(format!(
                "sieť: server dáva zdroj po častiach – viac ako {NAJVIAC_CASTI} požiadaviek"
            )));
        }
        self.casti += 1;
        zapocitaj_206(|p| p.docitani += 1);
        let r = format!("bytes={}-{}", self.poz, self.koniec - 1);
        let (o, _) = self
            .klient
            .ziadaj_s_opakovanim(&self.url, &[("Range", r.as_str())], self.klient.opakovani)
            .map_err(|e| chyba_docitania(e.to_string()))?;
        let usek = o.hlavicka.pole("content-range").and_then(rozober_rozsah);
        let mut telo = o.telo;
        self.po_kuskoch = telo.ramec() == http::Ramec::Kusy;
        match (o.hlavicka.stav, usek) {
            (206, Some(u)) if u.od <= self.poz && self.poz <= u.po => {
                if matches!((self.celkom, u.celkom), (Some(a), Some(b)) if a != b) {
                    return Err(chyba_docitania("sieť: zdroj sa na serveri zmenil (iná dĺžka)".into()));
                }
                preskoc(&mut telo, self.poz - u.od)?;
                self.koniec_casti = u.po.saturating_add(1);
            }
            // H448: prvé dočítanie dostalo úsek, ktorý končí pred polohou (\[F\] X96 25. 12.: znova `0-902`) –
            // server `Range` ignoruje a iné telo pre túto adresu nemá: stiahnuté telo je celý zdroj
            (206, Some(u)) if self.casti == 1 && u.po < self.poz => {
                zapocitaj_206(|p| p.ignoruje += 1);
                self.koniec = self.poz;
                return Ok(());
            }
            (206, Some(u)) => {
                return Err(chyba_docitania(format!(
                    "sieť: server odpovedal 206 s iným úsekom (od {} po {} namiesto od {})",
                    u.od, u.po, self.poz
                )));
            }
            // bez `Content-Range`: žiadaný úsek
            (206, None) => self.koniec_casti = self.koniec,
            // H448: prvé dočítanie, server `Range` nevzal a dal znova to isté telo (dĺžka = čo už prešlo) – celý zdroj
            (200, _)
                if self.casti == 1
                    && o.hlavicka.pole("content-length").and_then(|d| d.trim().parse::<u64>().ok())
                        == Some(self.poz) =>
            {
                zapocitaj_206(|p| p.ignoruje += 1);
                self.koniec = self.poz;
                return Ok(());
            }
            // server `Range` nevzal – celý zdroj od 0: preskočiť, čo už prešlo
            (200, _) => {
                preskoc(&mut telo, self.poz)?;
                self.koniec_casti = self.koniec;
            }
            // za koncom zdroja – nič ďalšie nie je
            (416, _) => {
                self.koniec = self.poz;
                return Ok(());
            }
            (s, _) if odmietnuta(s) => {
                return Err(chyba_docitania(format!("sieť: server adresu odmietol ({s})")));
            }
            (s, _) => return Err(chyba_docitania(format!("sieť: server odpovedal {s}"))),
        }
        self.telo = Some(Box::new(telo));
        Ok(())
    }
}

impl Read for Docitanie {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.poz >= self.koniec {
                // hotovo – dočítaná časť vráti spojenie do bazéna
                self.zavri_cast();
                return Ok(0);
            }
            let zostava = self.koniec_casti.min(self.koniec).saturating_sub(self.poz);
            match self.telo.as_mut() {
                Some(t) if zostava > 0 => {
                    let n = buf.len().min(usize::try_from(zostava).unwrap_or(usize::MAX));
                    return match t.read(&mut buf[..n]) {
                        Ok(0) => {
                            self.telo = None;
                            Err(std::io::Error::new(
                                std::io::ErrorKind::UnexpectedEof,
                                "časť tela je kratšia, ako server ohlásil",
                            ))
                        }
                        Ok(k) => {
                            self.poz += k as u64;
                            Ok(k)
                        }
                        Err(e) => {
                            if e.kind() != std::io::ErrorKind::Interrupted {
                                self.telo = None;
                            }
                            Err(e)
                        }
                    };
                }
                // časť je dočítaná (jej spojenie sa vráti do bazéna) – ďalšia
                _ => {
                    self.zavri_cast();
                    self.dalsia_cast()?;
                }
            }
        }
    }
}

/// Požiadavky `GET` s poľom `Range` na jednu adresu.
pub struct OtvaracHttp {
    klient: KlientHttp,
    url: Url,
}

impl std::fmt::Debug for OtvaracHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "OtvaracHttp({}, {:?})", if self.url.zabezpecene { "https" } else { "http" }, self.klient)
    }
}

impl OtvaracHttp {
    /// Otvárač adresy s predvoleným klientom ([`KlientHttp::novy`]).
    pub fn novy(adresa: &str, overenie: Option<Arc<dyn Overovac + Send + Sync>>) -> Vysledok<OtvaracHttp> {
        OtvaracHttp::s_klientom(KlientHttp::novy(overenie), adresa)
    }

    /// Otvárač adresy s vlastným nastavením klienta.
    pub fn s_klientom(klient: KlientHttp, adresa: &str) -> Vysledok<OtvaracHttp> {
        Ok(OtvaracHttp { klient, url: Url::rozober(adresa.trim()).map_err(chyba_siete)? })
    }
}

impl Otvarac for OtvaracHttp {
    fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
        self.otvor_rozsah(&format!("bytes={od}-"), znacka)
    }

    /// H169: úsek `bytes=od-po` – telo sa prečíta celé, spojenie ostane v bazéne na ďalšiu požiadavku.
    fn otvor_usek(&self, od: u64, po: u64, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
        self.otvor_rozsah(&format!("bytes={od}-{po}"), znacka)
    }
}

impl OtvaracHttp {
    fn otvor_rozsah(&self, rozsah: &str, znacka: Option<&str>) -> Vysledok<OdpovedRozsahu> {
        let mut polia: Vec<(&str, &str)> = vec![("Range", rozsah)];
        if let Some(z) = znacka {
            polia.push(("If-Range", z));
        }
        // H406: aj adresa po presmerovaniach – do denníka len `presmerovane=ano|nie`
        let (o, kde) = self.klient.ziadaj_http(&self.url, &polia).map_err(chyba_siete)?;
        let h = &o.hlavicka;
        Ok(OdpovedRozsahu {
            stav: h.stav,
            rozsah: h.pole("content-range").and_then(rozober_rozsah),
            dlzka_tela: h.pole("content-length").and_then(|d| d.trim().parse().ok()),
            znacka: silna_znacka(h),
            prijima_rozsahy: prijima_rozsahy(h),
            // H395: telo po kúskoch (RFC 9112 §7.1) – do denníka (`chunked=ano`)
            po_kuskoch: o.telo.ramec() == http::Ramec::Kusy,
            typ_obsahu: typ_obsahu(h),
            presmerovane: kde != self.url,
            telo: Box::new(o.telo),
        })
    }
}

/// **H406:** prvé slovo poľa `Content-Type` (RFC 9110 §8.3 – typ/podtyp pred `;`) do denníka – malými písmenami,
/// najviac 64 znakov z písmen, číslic a `/ . + - _`; iný text servera do denníka nejde (ako [`prijima_rozsahy`]).
fn typ_obsahu(h: &http::Hlavicka) -> Option<String> {
    let v = h.pole("content-type")?.split(';').next()?.trim().to_ascii_lowercase();
    (!v.is_empty()
        && v.len() <= 64
        && v.contains('/')
        && v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'+' | b'-' | b'_')))
    .then_some(v)
}

/// **H381:** pole `Accept-Ranges` (RFC 9110 §14.3) do denníka – len krátke slovo z písmen, číslic a `-`, `_`
/// (`bytes`, `none`); iný text servera do denníka nejde.
fn prijima_rozsahy(h: &http::Hlavicka) -> Option<String> {
    let v = h.pole("accept-ranges")?.trim().to_ascii_lowercase();
    (!v.is_empty() && v.len() <= 16 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
        .then_some(v)
}

#[cfg(test)]
mod skusky_h448 {
    use super::cele_boxy_mp4;

    fn bx(typ: &[u8; 4], obsah: usize) -> Vec<u8> {
        let mut v = ((8 + obsah) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(typ);
        v.resize(8 + obsah, 0xAB);
        v
    }

    /// H448: celé boxy áno (inicializácia `ftyp` + `moov`, segment `styp`/`moof` + `mdat`, 64-bitová veľkosť,
    /// `size` = 0 na konci); začiatok rezaný mimo hranice boxu, iný prvý box, text a MPEG-TS nie.
    #[test]
    fn h448_cele_boxy_mp4() {
        let init = [bx(b"ftyp", 20), bx(b"moov", 867)].concat();
        assert_eq!(init.len(), 903);
        assert!(cele_boxy_mp4(&init));
        let seg = [bx(b"styp", 16), bx(b"moof", 300), bx(b"mdat", 30_000)].concat();
        assert!(cele_boxy_mp4(&seg));
        assert!(cele_boxy_mp4(&[bx(b"moof", 100), bx(b"mdat", 500)].concat()));
        // 64-bitová veľkosť mdat a mdat po koniec (size = 0)
        let mut velky = bx(b"moof", 50);
        velky.extend_from_slice(&1u32.to_be_bytes());
        velky.extend_from_slice(b"mdat");
        velky.extend_from_slice(&(16u64 + 40).to_be_bytes());
        velky.resize(velky.len() + 40, 1);
        assert!(cele_boxy_mp4(&velky));
        let mut do_konca = bx(b"moof", 50);
        do_konca.extend_from_slice(&[0, 0, 0, 0]);
        do_konca.extend_from_slice(b"mdat");
        do_konca.resize(do_konca.len() + 99, 2);
        assert!(cele_boxy_mp4(&do_konca));
        // začiatky po častiach – hranica boxu nesedí
        for k in [7, 8, 64, 700, 1000, seg.len() - 1] {
            assert!(!cele_boxy_mp4(&seg[..k]), "{k}");
        }
        assert!(!cele_boxy_mp4(&init[..902]));
        // veľkosť < 8 nie
        let mut zla = bx(b"ftyp", 8);
        zla.extend_from_slice(&[0, 0, 0, 4]);
        zla.extend_from_slice(b"moov");
        assert!(!cele_boxy_mp4(&zla));
        // iný prvý box, text, MPEG-TS, prázdne
        assert!(!cele_boxy_mp4(&[bx(b"mdat", 100)].concat()));
        assert!(!cele_boxy_mp4(b"#EXTM3U\n#EXT-X-VERSION:7\n"));
        assert!(!cele_boxy_mp4(&[0x47u8; 188 * 4]));
        assert!(!cele_boxy_mp4(&[]));
    }
}
