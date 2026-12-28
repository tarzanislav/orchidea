//! **Kinovna v TV programe:** ktoré relácie už divák na svojom serveri má. Vlákno na pozadí drží spárovanie
//! a zoznam titulov ([`lyra_s3::ZoznamTitulov`] – celý raz, potom jedna požiadavka denne, vypnuté nič), porovnanie
//! s TV programom je celé v tomto počítači ([`Hladac`]).
//!
//! Adresa servera a tokeny sú v tajných údajoch ([`crate::tajne`]), zoznam titulov v pamäti programu
//! (`pamat/kinovna-tituly.txt`). Do denníka ani hlásení nejdú názvy titulov, adresa ani tokeny.

use crate::tajne::UloziskoTajnych;
use lyra_s3::typy::{rozober_json, tokeny_json, tokeny_z_json};
use lyra_s3::{
    Chyba, Klient, KrokTitulov, StavParovania, Tokeny, UlozenieTokenov, ZapnuteTituly, ZoznamTitulov,
};
use orchidea_siet::x509::Overenie;
use orchidea_tvprogram::text::kluc_nazvu;
use orchidea_tvprogram::{DruhTitulu, Index, Relacia, Titul};
use std::collections::HashSet;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const TAJNA_ADRESA: &str = "adresa-kinovna";
const TAJNY_TOKEN: &str = "token-kinovna";
/// Zoznam titulov v priečinku `pamat`.
pub const SUBOR: &str = "kinovna-tituly.txt";
/// Meno zariadenia, ktoré divák uvidí na serveri pri potvrdení kódu.
const MENO_ZARIADENIA: &str = "ORCHIDEA (Windows)";
/// Klient sa po hodine vytvorí nanovo (platnosť certifikátov sa posudzuje podľa času vzniku).
const OBNOVA_KLIENTA: Duration = Duration::from_secs(3600);
/// Počas prvého načítania sa značky doplnia po toľkých stranách.
const UKAZAT_PO: u32 = 5;

/// Čo o Kinovni vidí riadenie.
#[derive(Clone, Default)]
pub struct StavKinovny {
    /// meno servera bez cesty (len na obrazovku)
    pub server: Option<String>,
    pub sparovana: bool,
    /// kód na potvrdenie na serveri
    pub kod: Option<String>,
    pub sprava: Option<String>,
    pub nacitava: bool,
    pub filmov: usize,
    pub serialov: usize,
    pub tituly: Arc<Vec<Titul>>,
    /// zvyšuje sa so zmenou titulov
    pub verzia: u64,
}

impl std::fmt::Debug for StavKinovny {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StavKinovny(spárovaná {}, titulov {})", self.sparovana, self.tituly.len())
    }
}

enum Povel {
    Sparuj(String),
    ZrusParovanie,
    Odhlas,
    Zapnute(ZapnuteTituly),
}

struct Spolocne {
    stav: StavKinovny,
    zmena: bool,
}

/// Bežiaca Kinovna. Zánik vlákno ukončí a rozpracovaný zoznam uloží.
pub struct Kinovna {
    posli: Option<Sender<Povel>>,
    spolocne: Arc<Mutex<Spolocne>>,
    vlakno: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Kinovna {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kinovna({:?})", self.stav())
    }
}

impl Kinovna {
    pub fn spusti(
        priecinok: &Path,
        tajne: UloziskoTajnych,
        zapnute: ZapnuteTituly,
        zobud: Arc<dyn Fn() + Send + Sync>,
    ) -> Kinovna {
        let spolocne = Arc::new(Mutex::new(Spolocne { stav: StavKinovny::default(), zmena: false }));
        let (posli, prijmi) = channel();
        let mut v = Vlakno {
            priecinok: priecinok.to_path_buf(),
            tajne,
            zapnute,
            zobud,
            spolocne: spolocne.clone(),
            adresa: None,
            klient: None,
            zoznam: ZoznamTitulov::novy(""),
            parovanie: None,
            stran: 0,
        };
        v.nacitaj();
        let vlakno = std::thread::Builder::new().name("kinovna".into()).spawn(move || v.bez(&prijmi)).ok();
        Kinovna { posli: Some(posli), spolocne, vlakno }
    }

    fn povel(&self, p: Povel) {
        if let Some(s) = &self.posli {
            let _ = s.send(p);
        }
    }

    pub fn stav(&self) -> StavKinovny {
        self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).stav.clone()
    }

    /// Zmenilo sa niečo od posledného opýtania?
    pub fn vezmi_zmenu(&self) -> bool {
        std::mem::take(&mut self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).zmena)
    }

    /// Vypýta kód na spárovanie; doterajší server platí, kým divák nový nepotvrdí.
    pub fn sparuj(&self, adresa: &str) -> Result<(), String> {
        self.povel(Povel::Sparuj(uprav_adresu(adresa)?));
        Ok(())
    }

    pub fn zrus_parovanie(&self) {
        self.povel(Povel::ZrusParovanie);
    }

    pub fn odhlas(&self) {
        self.povel(Povel::Odhlas);
    }

    pub fn nastav(&self, z: ZapnuteTituly) {
        self.povel(Povel::Zapnute(z));
    }

    /// Ukončí vlákno; na požiadavku, ktorá práve beží, počká najviac `najdlhsie`.
    pub fn ukonci(&mut self, najdlhsie: Duration) {
        self.posli = None;
        let od = Instant::now();
        while self.vlakno.as_ref().is_some_and(|v| !v.is_finished()) && od.elapsed() < najdlhsie {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(v) = self.vlakno.take_if(|v| v.is_finished()) {
            let _ = v.join();
        }
    }
}

/// Adresa, ako ju človek napíše. Bez schémy: domáca sieť `http://`, inak `https://`.
fn uprav_adresu(a: &str) -> Result<String, String> {
    let a = a.trim();
    let a = if a.ends_with("://") { a } else { a.trim_end_matches('/') };
    if a.is_empty() || !a.bytes().all(|b| b.is_ascii_graphic()) || a.len() > 200 || a.contains(['?', '#']) {
        return Err("Skontroluj adresu servera Kinovny.".into());
    }
    let (schema, zvysok) = a.split_once("://").map_or((None, a), |(s, z)| (Some(s.to_ascii_lowercase()), z));
    let pocitac = zvysok.split('/').next().unwrap_or("");
    let meno = pocitac.rsplit_once(':').map_or(pocitac, |(m, _)| m).trim_matches(['[', ']']);
    if meno.is_empty() || pocitac.contains('@') {
        return Err("Skontroluj adresu servera Kinovny.".into());
    }
    let doma = match meno.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !meno.contains('.') || meno.ends_with(".local") || meno.ends_with(".lan"),
    };
    let schema = match schema.as_deref() {
        Some(s @ ("http" | "https")) => s,
        Some(_) => return Err("Adresa servera sa začína http:// alebo https://.".into()),
        None if doma => "http",
        None => "https",
    };
    Ok(format!("{schema}://{zvysok}"))
}

/// Tokeny zariadenia v tajných údajoch programu.
struct TajneTokeny(PathBuf, UloziskoTajnych);

impl UlozenieTokenov for TajneTokeny {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        Ok((self.1.nacitaj)(&self.0, TAJNY_TOKEN)
            .and_then(|t| rozober_json(t.as_bytes()).ok())
            .and_then(|j| tokeny_z_json(&j)))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        (self.1.uloz)(&self.0, TAJNY_TOKEN, &tokeny_json(t).zapis())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        (self.1.zmaz)(&self.0, TAJNY_TOKEN)
    }
}

struct Cakanie {
    klient: Klient,
    adresa: String,
    p: lyra_s3::Parovanie,
    dalsia: Instant,
    dokedy: Instant,
}

struct Vlakno {
    priecinok: PathBuf,
    tajne: UloziskoTajnych,
    zapnute: ZapnuteTituly,
    zobud: Arc<dyn Fn() + Send + Sync>,
    spolocne: Arc<Mutex<Spolocne>>,
    /// adresa spárovaného servera
    adresa: Option<String>,
    klient: Option<(Klient, Instant)>,
    zoznam: ZoznamTitulov,
    parovanie: Option<Cakanie>,
    /// strany prvého načítania od posledného ukázania značiek
    stran: u32,
}

impl Vlakno {
    fn subor(&self) -> PathBuf {
        self.priecinok.join("pamat").join(SUBOR)
    }

    fn zmen(&self, f: impl FnOnce(&mut StavKinovny)) {
        {
            let mut s = self.spolocne.lock().unwrap_or_else(PoisonError::into_inner);
            f(&mut s.stav);
            s.zmena = true;
        }
        (self.zobud)();
    }

    /// Stav po štarte programu (bez siete).
    fn nacitaj(&mut self) {
        let nacitaj = |m| (self.tajne.nacitaj)(&self.priecinok, m);
        if let (Some(a), Some(_)) = (nacitaj(TAJNA_ADRESA), nacitaj(TAJNY_TOKEN)) {
            let odtlacok = lyra_s3::tituly::odtlacok_servera(&a);
            self.zoznam = std::fs::read_to_string(self.subor())
                .ok()
                .and_then(|t| ZoznamTitulov::z_textu(&t, &odtlacok))
                .unwrap_or_else(|| ZoznamTitulov::novy(&odtlacok));
            self.adresa = Some(a);
        }
        self.ukaz(None);
    }

    /// Nový stav pre riadenie aj s titulmi.
    fn ukaz(&mut self, sprava: Option<String>) {
        self.stran = 0;
        let titul = |t: &lyra_s3::TitulServera| Titul {
            druh: if t.serial { DruhTitulu::Serial } else { DruhTitulu::Film },
            cislo: 0,
            nazov: t.nazov.clone(),
            povodny: t.povodny.clone().unwrap_or_default(),
            rok: t.rok.and_then(|r| i32::try_from(r).ok()),
            tmdb: t.tmdb,
            imdb: t.imdb.clone(),
            hodnotenie: None,
            dlzka: None,
            opis: None,
        };
        let tituly: Vec<Titul> =
            [false, true].iter().flat_map(|&s| self.zoznam.tituly(s).iter().map(titul)).collect();
        let (filmov, serialov) = (self.zoznam.pocet(false), self.zoznam.pocet(true));
        let nacitava = self.adresa.is_some() && self.zoznam.nacitava(self.zapnute);
        let server = self.adresa.as_deref().map(meno_servera);
        let sparovana = self.adresa.is_some();
        self.zmen(|s| {
            *s = StavKinovny {
                server,
                sparovana,
                kod: s.kod.take(),
                sprava,
                nacitava,
                filmov,
                serialov,
                tituly: Arc::new(tituly),
                verzia: s.verzia + 1,
            }
        });
    }

    fn uloz_zoznam(&mut self) {
        if self.adresa.is_none() || !self.zoznam.treba_ulozit() {
            return;
        }
        let c = self.subor();
        let nove = c.with_extension("nove");
        let _ = c.parent().map(std::fs::create_dir_all);
        // bez miesta na disku ostane starý súbor, program ide ďalej z pamäte
        let _ = std::fs::write(&nove, self.zoznam.text()).and_then(|()| std::fs::rename(&nove, &c));
    }

    fn novy_klient(&self, adresa: &str) -> Result<Klient, Chyba> {
        let overenie = adresa.starts_with("https://").then(|| {
            Box::new(Overenie::mozilla(crate::system::teraz()).0)
                as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
        });
        Klient::cez_siet(adresa, overenie, Box::new(TajneTokeny(self.priecinok.clone(), self.tajne)))
    }

    fn budenie(&self) -> Option<Duration> {
        if let Some(c) = &self.parovanie {
            return Some(c.dalsia.saturating_duration_since(Instant::now()));
        }
        self.adresa.as_ref()?;
        self.zoznam.budenie(crate::system::teraz(), self.zapnute)
    }

    fn bez(mut self, prijmi: &Receiver<Povel>) {
        loop {
            let povel = match self.budenie() {
                Some(d) => prijmi.recv_timeout(d),
                None => prijmi.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match povel {
                Ok(Povel::Sparuj(a)) => self.zacni_parovanie(a),
                Ok(Povel::ZrusParovanie) => self.koniec_parovania(None),
                Ok(Povel::Odhlas) => {
                    if let Some(a) = self.adresa.clone()
                        && let Ok(mut k) = self.novy_klient(&a)
                    {
                        let _ = k.odhlas();
                    }
                    self.zabudni(None);
                }
                Ok(Povel::Zapnute(z)) => {
                    self.zapnute = z;
                    self.ukaz(None);
                }
                Err(RecvTimeoutError::Timeout) if self.parovanie.is_some() => self.over_parovanie(),
                Err(RecvTimeoutError::Timeout) => self.krok(),
                Err(RecvTimeoutError::Disconnected) => {
                    self.uloz_zoznam();
                    return;
                }
            }
        }
    }

    fn krok(&mut self) {
        let Some(adresa) = self.adresa.clone() else { return };
        if self.klient.as_ref().is_none_or(|(_, od)| od.elapsed() >= OBNOVA_KLIENTA) {
            self.klient = self.novy_klient(&adresa).ok().map(|k| (k, Instant::now()));
        }
        let klient = &mut self.klient;
        let mut nacitaj = |f: &lyra_s3::FilterPoloziek| match klient {
            Some((k, _)) => k.polozky(f),
            None => Err(Chyba::Adresa("neplatná adresa servera".into())),
        };
        let nacitava = self.zoznam.nacitava(self.zapnute);
        match self.zoznam.krok(crate::system::teraz(), self.zapnute, &mut nacitaj) {
            KrokTitulov::Nic => return,
            KrokTitulov::Hotovo(zmena) => {
                self.stran += 1;
                let skoncilo = nacitava && !self.zoznam.nacitava(self.zapnute);
                let mal_spravu =
                    self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).stav.sprava.is_some();
                if skoncilo || mal_spravu || (zmena && (!nacitava || self.stran >= UKAZAT_PO)) {
                    self.ukaz(None);
                }
            }
            KrokTitulov::Chyba(Chyba::Nesparovane | Chyba::Odhlasene(_)) => {
                return self.zabudni(Some("Server Kinovny program odhlásil. Spáruj ho znova.".into()));
            }
            KrokTitulov::Chyba(_) => {
                let t = "Server Kinovny teraz neodpovedá. Skúsim to neskôr sám.";
                self.zmen(|s| s.sprava = Some(t.into()));
            }
        }
        self.uloz_zoznam();
    }

    fn zacni_parovanie(&mut self, adresa: String) {
        self.parovanie = None;
        let r = self.novy_klient(&adresa).and_then(|mut k| {
            k.platforma = "windows".into();
            let p = match k.parovanie_zacni(MENO_ZARIADENIA) {
                // server, ktorý túto platformu nepozná
                Err(e) if matches!(e.stav(), Some(400 | 422)) => {
                    k.platforma = lyra_s3::PLATFORMA.into();
                    k.parovanie_zacni(MENO_ZARIADENIA)
                }
                r => r,
            }?;
            Ok((k, p))
        });
        match r {
            Ok((klient, p)) => {
                let teraz = Instant::now();
                let kod = p.kod.clone();
                let dokedy = teraz + Duration::from_secs(p.plati_s.unwrap_or(600).min(3600));
                let dalsia = teraz + p.interval();
                self.parovanie = Some(Cakanie { klient, adresa, p, dalsia, dokedy });
                self.zmen(|s| (s.kod, s.sprava) = (Some(kod), None));
            }
            Err(e) => {
                let t = match e {
                    Chyba::Siet { .. } => "Na server Kinovny sa nedá pripojiť. Skontroluj adresu.",
                    _ => "Server na tejto adrese neodpovedal ako Kinovna. Skontroluj adresu.",
                };
                self.koniec_parovania(Some(t.into()));
            }
        }
    }

    fn koniec_parovania(&mut self, sprava: Option<String>) {
        self.parovanie = None;
        self.zmen(|s| (s.kod, s.sprava) = (None, sprava));
    }

    fn over_parovanie(&mut self) {
        let Some(c) = &mut self.parovanie else { return };
        let prepadol = "Kód už neplatí. Vypýtaj si nový.";
        match c.klient.parovanie_over(&c.p.kod) {
            Ok(StavParovania::Schvalene(_)) => {
                let Some(c) = self.parovanie.take() else { return };
                let ulozene = (self.tajne.uloz)(&self.priecinok, TAJNA_ADRESA, &c.adresa);
                self.klient = Some((c.klient, Instant::now()));
                self.zoznam = ZoznamTitulov::novy(&lyra_s3::tituly::odtlacok_servera(&c.adresa));
                self.adresa = Some(c.adresa);
                self.zmen(|s| s.kod = None);
                self.ukaz(ulozene.err().map(|e| format!("Spárovanie sa nepodarilo uložiť ({e}).")));
            }
            Ok(StavParovania::Prepadol) => self.koniec_parovania(Some(prepadol.into())),
            Ok(StavParovania::Iny(_)) => {
                self.koniec_parovania(Some("Server spárovanie odmietol.".into()));
            }
            Ok(StavParovania::Caka) | Err(_) if Instant::now() >= c.dokedy => {
                self.koniec_parovania(Some(prepadol.into()));
            }
            // výpadok siete otázku len odloží
            Ok(StavParovania::Caka) | Err(_) => c.dalsia = Instant::now() + c.p.interval(),
        }
    }

    /// Odhlásenie: adresa, tokeny aj zoznam preč.
    fn zabudni(&mut self, sprava: Option<String>) {
        for m in [TAJNA_ADRESA, TAJNY_TOKEN] {
            let _ = (self.tajne.zmaz)(&self.priecinok, m);
        }
        let _ = std::fs::remove_file(self.subor());
        (self.adresa, self.klient, self.parovanie) = (None, None, None);
        self.zoznam = ZoznamTitulov::novy("");
        self.zmen(|s| s.kod = None);
        self.ukaz(sprava);
    }
}

/// Meno servera z adresy (bez schémy a cesty).
fn meno_servera(a: &str) -> String {
    a.split_once("://").map_or(a, |(_, z)| z).split('/').next().unwrap_or("").to_string()
}

/// Porovnanie relácií s titulmi servera.
#[derive(Debug, Default)]
pub struct Hladac {
    verzia: u64,
    index: Index,
    /// filmy podľa názvu a pôvodného názvu, keď program nepovie rok
    dvojice: HashSet<(String, String)>,
}

impl Hladac {
    /// Nové tituly, ak sa odvtedy zmenili.
    pub fn obnov(&mut self, s: &StavKinovny) {
        if self.verzia == s.verzia {
            return;
        }
        self.verzia = s.verzia;
        // ten istý film dva razy (dve verzie) nie je nejasná zhoda
        let mut videne = HashSet::new();
        let tituly = s.tituly.iter().filter(|t| {
            videne.insert((t.druh == DruhTitulu::Serial, kluc_nazvu(&t.nazov), kluc_nazvu(&t.povodny), t.rok))
        });
        self.index = Index::novy(tituly.cloned());
        self.dvojice = s
            .tituly
            .iter()
            .filter(|t| t.druh == DruhTitulu::Film)
            .map(|t| (kluc_nazvu(&t.nazov), kluc_nazvu(&t.povodny)))
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && a != b)
            .collect();
    }

    /// Je relácia medzi titulmi servera, ako film alebo ako seriál (o jednotlivom diele zoznam nevie)? Neistá
    /// zhoda = nie.
    pub fn najdi(&mut self, r: &Relacia, z: ZapnuteTituly) -> Option<DruhTitulu> {
        if self.index.tituly().is_empty() {
            return None;
        }
        let dvojica = |p: &String| self.dvojice.contains(&(kluc_nazvu(&r.nazov), kluc_nazvu(p)));
        let druh = match self.index.najdi(r) {
            Some(t) => t.druh,
            None if r.rok.is_none()
                && r.cast.is_none()
                && r.seria.is_none()
                && r.povodny.as_ref().is_some_and(dvojica) =>
            {
                DruhTitulu::Film
            }
            None => return None,
        };
        let zapnuty = if druh == DruhTitulu::Film { z.filmy } else { z.serialy };
        zapnuty.then_some(druh)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tvprogram::Druh;

    #[test]
    fn adresa_servera() {
        let u = |a| uprav_adresu(a);
        assert_eq!(u(" kinovna.example/ ").unwrap(), "https://kinovna.example");
        assert_eq!(u("192.168.1.20:8080").unwrap(), "http://192.168.1.20:8080");
        assert_eq!(u("server").unwrap(), "http://server");
        assert_eq!(u("HTTP://kinovna.example/a").unwrap(), "http://kinovna.example/a");
        for zla in
            ["", "a b", "ftp://x.example", "https:// ", "https://meno:heslo@x.example", "x.example?a=1"]
        {
            assert!(u(zla).is_err(), "{zla}");
        }
        assert_eq!(meno_servera("https://kinovna.example:8443/a"), "kinovna.example:8443");
    }

    #[test]
    fn znacka_len_pri_istej_zhode() {
        let t = |druh, nazov: &str, povodny: &str, rok| Titul {
            druh,
            cislo: 0,
            nazov: nazov.into(),
            povodny: povodny.into(),
            rok: Some(rok),
            tmdb: None,
            imdb: None,
            hodnotenie: None,
            dlzka: None,
            opis: None,
        };
        let tituly = vec![
            t(DruhTitulu::Film, "Lipa a javor", "Linden and Maple", 2019),
            t(DruhTitulu::Film, "Lipa a javor", "Linden and Maple", 2019),
            t(DruhTitulu::Film, "Dub", "", 1998),
            t(DruhTitulu::Serial, "Záhradníci", "Gardeners", 2010),
        ];
        let mut h = Hladac::default();
        h.obnov(&StavKinovny { tituly: Arc::new(tituly), verzia: 1, ..Default::default() });
        let obe = ZapnuteTituly { filmy: true, serialy: true };
        let r = |druh, nazov: &str, povodny: Option<&str>, rok| Relacia {
            povodny: povodny.map(Into::into),
            rok,
            ..Relacia::nova("1", "a", 0, 6_000, nazov, druh)
        };
        let film = Some(DruhTitulu::Film);
        assert_eq!(
            h.najdi(&r(Druh::Film, "LIPA A JAVOR", None, Some(2020)), obe),
            film,
            "dve verzie, rok ±1"
        );
        assert_eq!(h.najdi(&r(Druh::Film, "Lipa a javor", None, Some(1975)), obe), None, "iný film");
        assert_eq!(h.najdi(&r(Druh::Film, "Dub", None, None), obe), None, "bez roku len názov nestačí");
        assert_eq!(h.najdi(&r(Druh::Film, "Lipa a javor", Some("Linden and Maple"), None), obe), film);
        let mut diel = r(Druh::Serial, "Záhradníci III (12)", None, None);
        diel.cast = Some(12);
        assert_eq!(h.najdi(&diel, obe), Some(DruhTitulu::Serial));
        assert_eq!(h.najdi(&diel, ZapnuteTituly { filmy: true, serialy: false }), None, "seriály vypnuté");
    }
}
