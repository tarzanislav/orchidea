//! **Zdroje súborov** – miestny súbor (cesta alebo `file://`), súbor zo siete (`http://`, `https://` cez vlastný
//! klient HTTP/TLS 1.3 balíka `orchidea-siet`, čítanie po blokoch požiadavkami `Range`, RFC 9110 §14) a živý prúd
//! bez dĺžky (MPEG-TS, MP3, Ogg, fMP4 – `orchidea_media::kontajner::otvor_zivy` nad `ZivyZdroj`, vlákno sťahovania).
//! **H395:** Matroska/WebM bez dĺžky (200 po kúskoch alebo do zatvorenia spojenia – filmy IPTV) ako súbor neznámej
//! dĺžky (`lyra_prud::ZdrojRozsahu` s `bez_dlzky`) – živý prúd Matrosku nevie.
//!
//! HLS (`.m3u8`, RFC 8216 – VOD aj živý zoznam) cez `lyra_prud::hls` (výber variantu, segmenty TS aj fMP4)
//! v kontajneri vo vlastnom vlákne (`lyra_prud::KontajnerVoVlakne` – fronta paketov s rozpočtom pamäte krabičky).

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::{self, Kontajner};
use orchidea_media::limity::Limity;
use orchidea_media::zdroj::{SuborovyZdroj, ZdrojBajtov};
use orchidea_media::zivy::ZivyZdroj;
use orchidea_siet::http::{self, Nastavenie, Odpoved, Prud};
use orchidea_siet::x509::Overenie;
use std::io::{BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Cesta zo `file://` URI (RFC 8089: `file:///a/b`, `file://localhost/a/b`; percentá sa dekódujú).
pub fn cesta_z_file_uri(u: &str) -> Option<String> {
    let z = u.strip_prefix("file://")?;
    let z = z.strip_prefix("localhost").unwrap_or(z);
    let b = z.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(x) =
                std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            v.push(x);
            i += 3;
            continue;
        }
        v.push(b[i]);
        i += 1;
    }
    Some(String::from_utf8_lossy(&v).into_owned())
}

/// Otvorený zdroj: kontajner a údaje pre vlastnosti.
#[derive(Debug)]
pub struct Otvoreny {
    pub kontajner: Box<dyn Kontajner>,
    pub velkost: Option<u64>,
    pub ziva: bool,
    /// Pri zániku zastaví vlákno sťahovania živého prúdu.
    pub straz: Option<StrazSiete>,
}

/// Zastaví vlákno sťahovania živého prúdu, keď súbor zanikne.
#[derive(Debug)]
pub struct StrazSiete(Arc<AtomicBool>);

impl Drop for StrazSiete {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Nastavenie sieťového zdroja (z volieb `http-header-fields`, `user-agent`, `referrer`, `network-timeout`).
#[derive(Debug, Clone, Default)]
pub struct VolbySiete {
    pub hlavicky: Vec<(String, String)>,
    pub cakanie: Option<Duration>,
}

/// Otvorí adresu ako kontajner.
pub fn otvor(adresa: &str, volby: &VolbySiete) -> Vysledok<Otvoreny> {
    let a = adresa.trim();
    let male = a.to_ascii_lowercase();
    if male.starts_with("http://") || male.starts_with("https://") {
        if male.split(['?', '#']).next().is_some_and(|c| c.ends_with(".m3u8")) {
            return otvor_hls(a, volby);
        }
        return otvor_siet(a, volby);
    }
    let cesta = cesta_z_file_uri(a).unwrap_or_else(|| a.to_string());
    let zdroj = SuborovyZdroj::otvor(&cesta)?;
    let velkost = zdroj.dlzka();
    let kontajner = kontajner::otvor(zdroj, Limity::default())?;
    Ok(Otvoreny { kontajner, velkost: Some(velkost), ziva: false, straz: None })
}

/// Stiahne celú adresu `http(s)://` do pamäte (externé titulky – `sub-add`), najviac `najviac` bajtov.
pub fn stiahni_cele(adresa: &str, volby: &VolbySiete, najviac: usize) -> Vysledok<Vec<u8>> {
    let overenie = Overenie::mozilla(teraz_s()).0;
    let o = ziadaj(adresa, volby, None, &overenie)?;
    let mut telo = o.telo;
    telo.cele(najviac).map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))
}

/// Čas zo systému (sekundy od 1970) pre overenie certifikátov – na krabičke ho nastaví SNTP (KLÍČ).
fn teraz_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn chyba_siete(e: http::Chyba) -> Chyba {
    Chyba::VstupVystup(format!("sieť: {e}"))
}

/// Jedna požiadavka GET s hlavičkami (a `Range`, ak `od` je zadané).
fn ziadaj(
    adresa: &str,
    volby: &VolbySiete,
    od: Option<u64>,
    overenie: &Overenie,
) -> Vysledok<Odpoved<BufReader<Prud>>> {
    let mut n = Nastavenie { overenie: Some(overenie), ..Nastavenie::default() };
    if let Some(c) = volby.cakanie {
        n.cakanie = c;
        n.necinnost = c.max(Duration::from_secs(5));
    }
    let rozsah = od.map(|o| format!("bytes={o}-"));
    let mut polia: Vec<(&str, &str)> = volby.hlavicky.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if let Some(r) = rozsah.as_deref() {
        polia.push(("Range", r));
    }
    let mut preloz = |meno: &str| http::preloz_systemom(meno).map_err(http::Chyba::Spojenie);
    let o = http::stiahni_s(adresa, &polia, &mut preloz, n).map_err(chyba_siete)?;
    if !(200..300).contains(&o.hlavicka.stav) {
        return Err(Chyba::VstupVystup(format!("server odpovedal {} {}", o.hlavicka.stav, o.hlavicka.dovod)));
    }
    Ok(o)
}

/// Celková dĺžka z `Content-Range: bytes a-b/celkom`.
fn celkova_dlzka(o: &Odpoved<BufReader<Prud>>) -> Option<u64> {
    let r = o.hlavicka.pole("content-range")?;
    r.rsplit_once('/')?.1.trim().parse().ok()
}

fn otvor_siet(adresa: &str, volby: &VolbySiete) -> Vysledok<Otvoreny> {
    // dôveryhodné autority (zoznam Mozilla) raz na súbor – každý ďalší blok ich použije znova
    let overenie = Overenie::mozilla(teraz_s()).0;
    let o = ziadaj(adresa, volby, Some(0), &overenie)?;
    let dlzka = o.hlavicka.pole("content-length").and_then(|d| d.trim().parse::<u64>().ok());
    if o.hlavicka.stav == 206
        && let Some(celkom) = celkova_dlzka(&o)
    {
        let zdroj = ZdrojSiete::novy(adresa, volby.clone(), celkom, o, overenie);
        let kontajner = kontajner::otvor(zdroj, Limity::default())?;
        return Ok(Otvoreny { kontajner, velkost: Some(celkom), ziva: false, straz: None });
    }
    match dlzka {
        // server bez čítania od pozície: malý súbor celý do pamäte
        Some(d) if d <= NAJVIAC_DO_PAMATE => {
            let mut telo = o.telo;
            let data = telo.cele(d as usize + 1).map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
            let velkost = data.len() as u64;
            let zdroj = orchidea_media::zdroj::PametovyZdroj::novy(data);
            let kontajner = kontajner::otvor(zdroj, Limity::default())?;
            Ok(Otvoreny { kontajner, velkost: Some(velkost), ziva: false, straz: None })
        }
        Some(d) if o.hlavicka.stav == 200 => {
            let znacka = znacka_odpovede(&o);
            otvor_od_nuly(adresa, volby, Some(d), znacka, false, Box::new(o.telo))
        }
        Some(_) => {
            Err(Chyba::Chybajuce("server nepodporuje čítanie od pozície (Range) a súbor je veľký".into()))
        }
        None => {
            // **H395:** 200 bez dĺžky (po kúskoch alebo do zatvorenia spojenia) – Matroska/WebM (živý prúd ju nevie;
            // filmy IPTV) ako súbor neznámej dĺžky postupným čítaním, ostatné (MPEG-TS, rádio, fMP4) živý prúd
            let po_kuskoch = o.telo.ramec() == http::Ramec::Kusy;
            let stav = o.hlavicka.stav;
            let znacka = znacka_odpovede(&o);
            let mut telo = o.telo;
            let zaciatok = zaciatok_tela(&mut telo, 4096)?;
            let matroska = matches!(
                kontajner::rozpoznaj(&zaciatok),
                Some(kontajner::FormatKontajnera::Matroska | kontajner::FormatKontajnera::WebM)
            );
            let telo: Box<dyn Read + Send> = Box::new(std::io::Cursor::new(zaciatok).chain(telo));
            if matroska && stav == 200 {
                otvor_od_nuly(adresa, volby, None, znacka, po_kuskoch, telo)
            } else {
                otvor_zivy(telo)
            }
        }
    }
}

/// H395: prvých najviac `n` bajtov tela (menej len na konci) – na rozpoznanie kontajnera.
fn zaciatok_tela(telo: &mut impl Read, n: usize) -> Vysledok<Vec<u8>> {
    let mut v = Vec::with_capacity(n);
    telo.take(n as u64).read_to_end(&mut v).map_err(|e| Chyba::VstupVystup(format!("sieť: {e}")))?;
    Ok(v)
}

/// Silná značka verzie (`ETag` bez `W/`, RFC 9110 §13.1.5) – `If-Range` pri ďalších požiadavkách.
fn znacka_odpovede(o: &Odpoved<BufReader<Prud>>) -> Option<String> {
    o.hlavicka
        .pole("etag")
        .map(str::trim)
        .filter(|z| z.len() >= 2 && z.starts_with('"') && z.ends_with('"'))
        .map(str::to_string)
}

/// **H381:** veľký súbor zo servera, ktorý na `bytes=0-` poslal celý súbor (200 – RFC 9110 §14.2 to dovoľuje; filmy
/// IPTV Xtream): zdroj `lyra_prud::ZdrojRozsahu` – telo tejto odpovede je prúd od bajtu 0 (žiadne spojenie navyše),
/// pri prvom skoku sa skúsi `Range` od pozície; server, ktorý `Range` nevie vôbec, sa číta postupne (veľký skok =
/// jasná chyba „nedovoľuje pretáčanie“). Nič sa nesťahuje celé do pamäte. **H395:** `dlzka` `None` = server dĺžku
/// neposlal (`lyra_prud::NEZNAMA_DLZKA`, kým prúd neskončí).
fn otvor_od_nuly(
    adresa: &str,
    volby: &VolbySiete,
    dlzka: Option<u64>,
    znacka: Option<String>,
    po_kuskoch: bool,
    telo: Box<dyn Read + Send>,
) -> Vysledok<Otvoreny> {
    use lyra_prud::{OdpovedRozsahu, Otvorenie, VolbyRozsahu, ZdrojRozsahu};
    let overenie: Option<Arc<dyn orchidea_siet::tls::Overovac + Send + Sync>> =
        if adresa.get(..8).is_some_and(|z| z.eq_ignore_ascii_case("https://")) {
            Some(Arc::new(Overenie::mozilla(teraz_s()).0))
        } else {
            None
        };
    let mut klient = lyra_prud::KlientHttp::novy(overenie).s_hlavickami(volby.hlavicky.clone());
    if let Some(c) = volby.cakanie {
        klient.cakanie = c;
        klient.necinnost = c.max(Duration::from_secs(5));
    }
    let prva = OdpovedRozsahu {
        stav: 200,
        rozsah: None,
        dlzka_tela: dlzka,
        znacka,
        prijima_rozsahy: None,
        po_kuskoch,
        typ_obsahu: None,
        presmerovane: false,
        telo,
    };
    let otvarac = PrvaOdpoved {
        prva: Mutex::new(Some(prva)),
        dalej: lyra_prud::OtvaracHttp::s_klientom(klient, adresa)?,
    };
    let v = VolbyRozsahu { bez_dlzky: true, ..VolbyRozsahu::default() };
    match ZdrojRozsahu::otvor(Arc::new(otvarac), v)? {
        Otvorenie::Rozsah(z) => {
            let kontajner = kontajner::otvor(z, Limity::default())?;
            Ok(Otvoreny { kontajner, velkost: dlzka, ziva: false, straz: None })
        }
        Otvorenie::BezRozsahu(_) => {
            Err(Chyba::Chybajuce("server nepodporuje čítanie od pozície (Range) a súbor je veľký".into()))
        }
    }
}

/// H381: otvárač, ktorý na prvú požiadavku od 0 vráti už prijatú odpoveď (jej telo je prúd od začiatku), ďalšie idú
/// na sieť.
struct PrvaOdpoved {
    prva: Mutex<Option<lyra_prud::OdpovedRozsahu>>,
    dalej: lyra_prud::OtvaracHttp,
}

impl lyra_prud::Otvarac for PrvaOdpoved {
    fn otvor(&self, od: u64, znacka: Option<&str>) -> Vysledok<lyra_prud::OdpovedRozsahu> {
        if od == 0
            && znacka.is_none()
            && let Some(o) = self.prva.lock().unwrap_or_else(|e| e.into_inner()).take()
        {
            return Ok(o);
        }
        self.dalej.otvor(od, znacka)
    }

    fn otvor_usek(&self, od: u64, po: u64, znacka: Option<&str>) -> Vysledok<lyra_prud::OdpovedRozsahu> {
        self.dalej.otvor_usek(od, po, znacka)
    }
}

/// Najviac bajtov, ktoré sa stiahnu celé do pamäte (server bez `Range`).
const NAJVIAC_DO_PAMATE: u64 = 64 << 20;
/// Blok čítania zo siete.
const BLOK: u64 = 1 << 20;
/// Najviac blokov v pamäti (8 MiB).
const BLOKOV: usize = 8;

/// HLS: zoznam a segmenty sťahuje a číta vlákno `lyra_prud` (otvorenie čaká najviac `cakanie`, inak 30 s).
fn otvor_hls(adresa: &str, volby: &VolbySiete) -> Vysledok<Otvoreny> {
    use lyra_prud::{Otvaranie, VolbyHls, VolbyVlakna, hls};
    let overenie: Option<Arc<dyn orchidea_siet::tls::Overovac + Send + Sync>> =
        if adresa.get(..8).is_some_and(|z| z.eq_ignore_ascii_case("https://")) {
            Some(Arc::new(Overenie::mozilla(teraz_s()).0))
        } else {
            None
        };
    let klient = lyra_prud::KlientHttp::novy(overenie).s_hlavickami(volby.hlavicky.clone());
    let st: Arc<dyn hls::Stahovac> = Arc::new(klient);
    let a = adresa.to_string();
    let vlakno = VolbyVlakna { najviac_bajtov: lyra_prud::predvoleny_rozpocet(), ..VolbyVlakna::default() };
    let k = Otvaranie::spusti(
        move || Ok(Box::new(hls::otvor(st, &a, VolbyHls::default())?) as Box<dyn Kontajner>),
        vlakno,
    )?
    .cakaj(volby.cakanie.unwrap_or(Duration::from_secs(30)))?;
    let ziva = k.trvanie_ns().is_none();
    Ok(Otvoreny { kontajner: Box::new(k), velkost: None, ziva, straz: None })
}

/// Živý prúd bez dĺžky: vlákno sťahuje do `ZivyZdroj`, kontajner sa otvorí, keď je v okne aspoň 1 MiB.
fn otvor_zivy(mut telo: Box<dyn Read + Send>) -> Vysledok<Otvoreny> {
    let zivy = ZivyZdroj::novy(32 << 20);
    let zastav = Arc::new(AtomicBool::new(false));
    let (z, s) = (zivy.clone(), zastav.clone());
    std::thread::Builder::new()
        .name("lyra-siet".into())
        .spawn(move || {
            let mut b = vec![0u8; 64 * 1024];
            while !s.load(Ordering::Acquire) {
                match telo.read(&mut b) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut hotovo = 0;
                        while hotovo < n && !s.load(Ordering::Acquire) {
                            let k = z.pridaj(&b[hotovo..n]);
                            hotovo += k;
                            if k == 0 {
                                std::thread::sleep(Duration::from_millis(50));
                            }
                        }
                    }
                }
            }
            z.ukonci();
        })
        .map_err(|e| Chyba::VstupVystup(format!("vlákno siete: {e}")))?;
    for _ in 0..200 {
        if zivy.v_okne() >= 1 << 20 || zivy.skonceny() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let kontajner = kontajner::otvor_zivy(zivy, Limity::default())?;
    Ok(Otvoreny { kontajner, velkost: None, ziva: true, straz: Some(StrazSiete(zastav)) })
}

/// Súbor na webe s čítaním od pozície (bloky po 1 MiB, súvislé čítanie pokračuje tým istým spojením).
struct ZdrojSiete {
    adresa: String,
    volby: VolbySiete,
    dlzka: u64,
    overenie: Overenie,
    stav: Mutex<StavSiete>,
}

struct StavSiete {
    bloky: Vec<(u64, Arc<[u8]>)>,
    /// otvorené spojenie a poloha, kde pokračuje
    prud: Option<(u64, Odpoved<BufReader<Prud>>)>,
}

impl std::fmt::Debug for ZdrojSiete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZdrojSiete({} B)", self.dlzka)
    }
}

impl ZdrojSiete {
    fn novy(
        adresa: &str,
        volby: VolbySiete,
        dlzka: u64,
        o: Odpoved<BufReader<Prud>>,
        overenie: Overenie,
    ) -> ZdrojSiete {
        ZdrojSiete {
            adresa: adresa.to_string(),
            volby,
            dlzka,
            overenie,
            stav: Mutex::new(StavSiete { bloky: Vec::new(), prud: Some((0, o)) }),
        }
    }

    fn blok(&self, s: &mut StavSiete, zaciatok: u64) -> Vysledok<Arc<[u8]>> {
        if let Some(i) = s.bloky.iter().position(|(z, _)| *z == zaciatok) {
            let b = s.bloky.remove(i);
            let d = b.1.clone();
            s.bloky.push(b);
            return Ok(d);
        }
        let n = BLOK.min(self.dlzka.saturating_sub(zaciatok)) as usize;
        let mut pokus = 0;
        loop {
            if s.prud.as_ref().is_none_or(|(p, _)| *p != zaciatok) {
                s.prud = Some((zaciatok, ziadaj(&self.adresa, &self.volby, Some(zaciatok), &self.overenie)?));
            }
            let Some((poloha, o)) = s.prud.as_mut() else { continue };
            let mut d = vec![0u8; n];
            let mut hotovo = 0;
            let mut chyba = None;
            while hotovo < n {
                match o.telo.read(&mut d[hotovo..]) {
                    Ok(0) => break,
                    Ok(k) => hotovo += k,
                    Err(e) => {
                        chyba = Some(e);
                        break;
                    }
                }
            }
            if hotovo == n {
                *poloha += n as u64;
                let d: Arc<[u8]> = d.into();
                if s.bloky.len() >= BLOKOV {
                    s.bloky.remove(0);
                }
                s.bloky.push((zaciatok, d.clone()));
                return Ok(d);
            }
            // spojenie sa prerušilo – raz znova od začiatku bloku
            s.prud = None;
            pokus += 1;
            if pokus >= 2 {
                return Err(Chyba::VstupVystup(format!(
                    "sieť: blok od {zaciatok} neprečítaný ({})",
                    chyba.map_or("koniec spojenia".to_string(), |e| e.to_string())
                )));
            }
        }
    }
}

impl ZdrojBajtov for ZdrojSiete {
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
            let z = p / BLOK * BLOK;
            let b = self.blok(&mut s, z)?;
            let od = (p - z) as usize;
            let k = (b.len() - od).min(ciel.len() - hotovo);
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
mod skusky {
    use super::*;

    #[test]
    fn file_uri_na_cestu() {
        assert_eq!(cesta_z_file_uri("file:///tmp/a%20b.mkv").as_deref(), Some("/tmp/a b.mkv"));
        assert_eq!(cesta_z_file_uri("file://localhost/x").as_deref(), Some("/x"));
        assert_eq!(cesta_z_file_uri("file:///a%2").as_deref(), Some("/a%2"));
        assert_eq!(cesta_z_file_uri("/tmp/a.mkv"), None);
    }

    #[test]
    fn neexistujuci_subor_je_chyba() {
        assert!(otvor("/neexistuje/lyra.mkv", &VolbySiete::default()).is_err());
        let kratko = VolbySiete { cakanie: Some(Duration::from_secs(5)), ..VolbySiete::default() };
        assert!(otvor("https://priklad.invalid/zoznam.m3u8", &kratko).is_err());
    }
}
