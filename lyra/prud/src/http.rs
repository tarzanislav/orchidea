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
    preloz: Mutex<Prekladac>,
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
            preloz: Mutex::new(Box::new(|m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie))),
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
        KlientHttp { preloz: Mutex::new(preloz), ..self }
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
        let r = rozsah.map(|(d, p)| format!("bytes={p}-{}", p + d - 1));
        let polia: Vec<(&str, &str)> = r.as_deref().map(|r| ("Range", r)).into_iter().collect();
        let (o, kde) = self.ziadaj_s_opakovanim(&url, &polia, opakovani)?;
        let kde = (kde != url).then(|| kde.to_string());
        match (o.hlavicka.stav, rozsah) {
            (200, None) | (206, Some(_)) => Ok((Box::new(o.telo), kde)),
            // H446 (skúška 25. 12., 02 X96): server IPTV dáva segmenty zvuku fMP4 so stavom 206 aj bez `Range`.
            // Ak úsek začína od bajtu 0 (alebo `Content-Range` chýba), je to celé telo – prijať ako 200.
            (206, None) if rozsah_od_zaciatku(o.hlavicka.pole("content-range")) => {
                Ok((Box::new(o.telo), kde))
            }
            // server nečíta od pozície: preskočiť začiatok a vziať len úsek
            (200, Some((d, p))) => {
                let mut telo = o.telo;
                std::io::copy(&mut (&mut telo).take(p), &mut std::io::sink())
                    .map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
                Ok((Box::new(telo.take(d)), kde))
            }
            (s, _) if odmietnuta(s) => Err(Chyba::VstupVystup(format!(
                "sieť: server adresu odmietol ({s}) – podpísaná adresa vypršala, treba nový plán"
            ))),
            (s, _) => Err(Chyba::VstupVystup(format!("sieť: server odpovedal {s}"))),
        }
    }
}

/// H446: `Content-Range` (RFC 9110 §14.4) začína od bajtu 0 alebo chýba – odpoveď 206 bez požiadavky `Range`
/// potom nesie celé telo od začiatku a dá sa čítať ako 200. Iný začiatok (napr. `bytes 500-999/1000`) nie.
fn rozsah_od_zaciatku(pole: Option<&str>) -> bool {
    let Some(p) = pole else { return true };
    let p = p.trim();
    let Some(zvysok) = p.strip_prefix("bytes").map(str::trim_start) else { return false };
    zvysok.split('-').next().is_some_and(|z| z.trim() == "0")
}

#[cfg(test)]
mod h446_skusky {
    use super::rozsah_od_zaciatku;

    #[test]
    fn h446_206_bez_range_od_zaciatku() {
        assert!(rozsah_od_zaciatku(None));
        assert!(rozsah_od_zaciatku(Some("bytes 0-1023/1024")));
        assert!(rozsah_od_zaciatku(Some("bytes 0-1023/*")));
        assert!(rozsah_od_zaciatku(Some(" bytes  0-9/10 ")));
        assert!(!rozsah_od_zaciatku(Some("bytes 500-999/1000")));
        assert!(!rozsah_od_zaciatku(Some("bytes */1000")));
        assert!(!rozsah_od_zaciatku(Some("items 0-9/10")));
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
