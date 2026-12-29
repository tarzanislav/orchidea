//! **Synchronizácia s inými počítačmi cez web** (služba „výmena“, [`orchidea_vymena`]): pripojenie, spojenie so
//! službou a beh na pozadí. Čo je v záznamoch, rieši [`crate::riadenie`].
//!
//! - predvolene vypnutá; adresu služby zadá človek, v kóde nie je,
//! - adresa a tajomstvo sú spolu zašifrované cez Windows (DPAPI, [`TAJNE`]), nikdy nie v spoločnom priečinku ani
//!   v denníku; zakladací kód sa neukladá vôbec,
//! - Večernica na tom istom počítači a ORCHIDEA si pozvánku odovzdajú cez [`crate::poverenie`]; pripojenie potvrdí
//!   človek,
//! - naraz beží najviac jedno volanie, okno naň nečaká,
//! - služba sa pýta pri spustení, pri návrate do okna a raz za [`KOLO`]; keď sa s oknom dlho nič nerobí, raz za
//!   [`KOLO_POKOJ`]. Čakanie po chybe určuje [`Klient`].

use crate::poverenie::Spolocna;
use crate::tajne::UloziskoTajnych;
use orchidea_kryptografia::{Odtlacok, sha2::Sha256};
use orchidea_siet::http::{self, Url};
use orchidea_vymena::{
    Klient, Kluce, Kolo, Metoda, Odpoved, Okolie, Sluzba, Stav, Tajomstvo, Volanie, Zalozenie, Zastavene,
    Zrusenie,
};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Meno tajného údaja: adresa služby a kód domácnosti.
pub const TAJNE: &str = "vymena";
/// Adresa a kód domácnosti, pri ktorej zakladaní neprišla odpoveď: na serveri už môže byť.
const ZAKLADA: &str = "vymena-zaklada";
const SUBOR_STAVU: &str = "vymena.json";
/// Odtlačok pozvánky, na ktorú človek povedal nie.
const SUBOR_NIE: &str = "vymena-nie.txt";
const NAJVIAC_ODPOVED: usize = 4 << 20;
const KOLO: Duration = Duration::from_secs(5 * 60);
const KOLO_POKOJ: Duration = Duration::from_secs(30 * 60);
/// Keď je čo zapísať alebo sa človek vrátil do okna.
const KOLO_SKOR: Duration = Duration::from_secs(60);

/// Spojenie so službou na adrese (skúšky dodajú vlastné).
pub type Siet = fn(&str) -> Box<dyn Sluzba + Send>;

/// Skutočná služba cez vlastné HTTPS.
struct Web {
    adresa: String,
}

pub fn web(adresa: &str) -> Box<dyn Sluzba + Send> {
    Box::new(Web { adresa: adresa.into() })
}

impl Web {
    fn ziadaj(&self, v: &Volanie<'_>) -> Result<Odpoved, http::Chyba> {
        let url = Url::rozober(&format!("{}{}", self.adresa, v.cesta))?;
        let (overenie, _) = orchidea_siet::x509::Overenie::mozilla(crate::system::teraz());
        let n = http::Nastavenie {
            cakanie: Duration::from_secs(15),
            necinnost: Duration::from_secs(30),
            presmerovani: 0,
            overenie: Some(&overenie),
        };
        let mut preloz = |m: &str| http::preloz_systemom(m).map_err(http::Chyba::Spojenie);
        let spojenie = http::otvor(&url, &mut preloz, &n)?;
        let pristup = format!("Bearer {}", v.pristup);
        let mut polia = vec![("Authorization", pristup.as_str())];
        polia.extend(v.hlavicka.as_ref().map(|(k, h)| (*k, h.as_str())));
        polia.extend(v.telo.map(|_| ("Content-Type", "text/plain")));
        let metoda = match v.metoda {
            Metoda::Get => http::Metoda::Get,
            Metoda::Put => http::Metoda::Put,
            Metoda::Post => http::Metoda::Post,
            Metoda::Delete => http::Metoda::Delete,
        };
        let mut o = http::ziadaj_s(spojenie, metoda, &url, &polia, v.telo.map(str::as_bytes))?;
        let telo = o.telo.cele(NAJVIAC_ODPOVED).map_err(http::Chyba::Spojenie)?;
        Ok(Odpoved {
            stav: o.hlavicka.stav,
            pockaj_s: o.hlavicka.pole("retry-after").and_then(|t| t.trim().parse().ok()),
            telo: String::from_utf8_lossy(&telo).into_owned(),
        })
    }
}

impl Sluzba for Web {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        self.ziadaj(v).ok()
    }
}

/// Adresa služby bez lomky na konci: len `https://` a meno servera.
fn adresa_sluzby(t: &str) -> Option<String> {
    let t = t.trim().trim_end_matches('/').to_ascii_lowercase();
    let h = t.strip_prefix("https://")?;
    let znaky = h.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'));
    let kraje = |z: char| matches!(z, '.' | '-');
    (znaky && h.contains('.') && !h.starts_with(kraje) && !h.ends_with(kraje)).then_some(t.clone())
}

/// Kam a s akým tajomstvom sa pripája.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pripojenie {
    adresa: String,
    tajomstvo: Tajomstvo,
}

impl Pripojenie {
    /// Pozvánka je adresa a kód v jednom texte, v ľubovoľnom poradí.
    fn citaj(t: &str) -> Result<Pripojenie, String> {
        let (adresy, kod): (Vec<&str>, Vec<&str>) = t.split_whitespace().partition(|s| s.contains("://"));
        let adresa = match adresy.as_slice() {
            [a] => adresa_sluzby(a),
            _ => None,
        };
        let adresa = adresa.ok_or("V pozvánke chýba adresa, ktorá sa začína https://.")?;
        let tajomstvo = Tajomstvo::z_kodu(&kod.concat())
            .map_err(|_| "Kód v pozvánke nesedí, pravdepodobne je v ňom preklep.".to_string())?;
        Ok(Pripojenie { adresa, tajomstvo })
    }

    fn text(&self) -> String {
        format!("{} {}", self.adresa, self.tajomstvo.kod())
    }

    fn odtlacok(&self) -> String {
        Sha256::z(self.text().as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[derive(Debug)]
enum Uloha {
    Zaloz(String),
    Kolo { hned: bool },
    ZmazVsetko,
}

enum Vysledok {
    Zalozenie(Zalozenie),
    Kolo(Kolo),
    ZmazVsetko(Zrusenie),
}

struct Prostredie {
    teraz: i64,
    subor: PathBuf,
}

impl Okolie for Prostredie {
    fn teraz(&self) -> i64 {
        self.teraz
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        http::nahoda_jadra(b.len()).map(|n| b.copy_from_slice(&n)).is_ok()
    }
    fn uloz(&mut self, s: &Stav) {
        // bez uloženia sa po páde len zopakuje práca, poradie rastie podľa času
        let _ = crate::pamat::vymen(&self.subor, &s.zapis());
    }
    fn pockaj(&mut self, s: i64) {
        std::thread::sleep(Duration::from_secs(s.clamp(0, 5) as u64));
    }
}

/// Čo ukázať v Nastaveniach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavVymeny {
    Vypnuta,
    /// zakladá sa alebo ešte neprebehlo prvé kolo
    Pripaja,
    /// naposledy prebehla v tomto čase
    Hotova(i64),
    /// prebehla, ale časť údajov server neprijal
    Odmietnuta(i64),
    /// služba neodpovedá; naposledy prebehla v tomto čase
    Caka(Option<i64>),
    Plna,
    Neznama,
    Zrusena,
}

pub struct Vymena {
    priecinok: PathBuf,
    pamat: PathBuf,
    tajne: UloziskoTajnych,
    zariadenie: String,
    siet: Siet,
    spolocna: Spolocna,
    pripojenie: Option<Pripojenie>,
    /// `None` aj vtedy, keď práve beží volanie
    klient: Option<Klient>,
    bezi: Option<JoinHandle<(Klient, Vysledok)>>,
    /// ešte nevieme, či služba tajomstvo pozná
    nove: bool,
    posledne: Option<Instant>,
    /// človek chce poslať všetko hneď
    hned: bool,
    kolo: Option<Kolo>,
    odmietnute: bool,
    uspech: Option<i64>,
}

impl std::fmt::Debug for Vymena {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vymena({:?})", self.stav())
    }
}

impl Vymena {
    pub fn nacitaj(
        priecinok: &Path,
        tajne: UloziskoTajnych,
        zariadenie: &str,
        siet: Siet,
        spolocna: Spolocna,
    ) -> Vymena {
        let mut v = Vymena {
            priecinok: priecinok.into(),
            pamat: priecinok.join("pamat"),
            tajne,
            zariadenie: zariadenie.into(),
            siet,
            spolocna,
            pripojenie: None,
            klient: None,
            bezi: None,
            nove: false,
            posledne: None,
            hned: false,
            kolo: None,
            odmietnute: false,
            uspech: None,
        };
        if let Some(p) = (tajne.nacitaj)(priecinok, TAJNE).and_then(|t| Pripojenie::citaj(&t).ok()) {
            let stav = std::fs::read_to_string(v.pamat.join(SUBOR_STAVU)).ok().and_then(|t| Stav::citaj(&t));
            v.zapni(p, stav.unwrap_or_default());
        }
        v
    }

    fn zapni(&mut self, p: Pripojenie, stav: Stav) {
        let klient = Klient::novy(Kluce::z_tajomstva(&p.tajomstvo), &self.zariadenie, stav);
        // zastavenú znova spustí len človek
        self.kolo = klient.zastavene().map(Kolo::Zastavene);
        (self.klient, self.pripojenie, self.posledne, self.uspech) = (Some(klient), Some(p), None, None);
    }

    pub fn zapnuta(&self) -> bool {
        self.pripojenie.is_some()
    }

    pub fn stav(&self) -> StavVymeny {
        if !self.zapnuta() {
            return StavVymeny::Vypnuta;
        }
        match self.kolo {
            None => StavVymeny::Pripaja,
            Some(Kolo::Hotovo) if self.odmietnute => StavVymeny::Odmietnuta(self.uspech.unwrap_or(0)),
            Some(Kolo::Hotovo) => StavVymeny::Hotova(self.uspech.unwrap_or(0)),
            Some(Kolo::Cakaj(_)) => StavVymeny::Caka(self.uspech),
            Some(Kolo::Plna) => StavVymeny::Plna,
            Some(Kolo::Zastavene(Zastavene::Neznama)) => StavVymeny::Neznama,
            Some(Kolo::Zastavene(Zastavene::Zrusena)) => StavVymeny::Zrusena,
        }
    }

    /// Text, ktorým sa pripojí ďalší počítač. Je tajný, ukáže sa len na požiadanie.
    pub fn pozvanka(&self) -> Option<String> {
        self.pripojenie.as_ref().filter(|_| !self.nove).map(Pripojenie::text)
    }

    /// Prvý počítač: nové náhodné tajomstvo a založenie domácnosti.
    pub fn zaloz(&mut self, adresa: &str, zakladaci_kod: &str, teraz: i64) -> Result<(), String> {
        self.smie_zacat()?;
        let adresa = adresa_sluzby(adresa).ok_or("Adresa služby sa začína https://.")?;
        if zakladaci_kod.trim().is_empty() {
            return Err("Zadaj zakladací kód.".into());
        }
        // minule neprišla odpoveď: domácnosť s tým istým tajomstvom už môže byť založená
        let zacate = (self.tajne.nacitaj)(&self.priecinok, ZAKLADA).and_then(|t| Pripojenie::citaj(&t).ok());
        let p = match zacate.filter(|p| p.adresa == adresa) {
            Some(p) => p,
            None => {
                let nahodne = http::nahoda_jadra(16).ok().and_then(|b| b.try_into().ok());
                let nahodne = nahodne.ok_or("Windows nedal náhodné číslo, skús to znova.")?;
                Pripojenie { adresa, tajomstvo: Tajomstvo::nove(nahodne) }
            }
        };
        self.zapni(p, Stav::default());
        self.nove = true;
        self.spusti(Uloha::Zaloz(zakladaci_kod.into()), teraz);
        Ok(())
    }

    /// Ďalší počítač: pozvánka z prvého.
    pub fn pripoj(&mut self, pozvanka: &str) -> Result<(), String> {
        self.smie_zacat()?;
        let p = Pripojenie::citaj(pozvanka)?;
        self.zapni(p, Stav::default());
        self.nove = true;
        Ok(())
    }

    /// Iné spojenie so službou a iná spoločná pozvánka (skúšky).
    pub fn nastav_siet(&mut self, siet: Siet, spolocna: Spolocna) {
        (self.siet, self.spolocna) = (siet, spolocna);
    }

    fn spolocna_pozvanka(&self) -> Option<Pripojenie> {
        (self.spolocna.nacitaj)().and_then(|t| Pripojenie::citaj(&t).ok())
    }

    /// Iný program na tomto počítači už synchronizuje a človek sa ešte nerozhodol, či sa má pripojiť aj ORCHIDEA.
    /// Vráti adresu služby.
    pub fn ponuka(&self) -> Option<String> {
        let p = if self.zapnuta() { None } else { self.spolocna_pozvanka() }?;
        let nie = std::fs::read_to_string(self.pamat.join(SUBOR_NIE)).ok();
        (nie.as_deref() != Some(&p.odtlacok())).then_some(p.adresa)
    }

    pub fn prijmi_ponuku(&mut self) -> Result<(), String> {
        let p = self.spolocna_pozvanka().ok_or("Pozvánka už na tomto počítači nie je.")?;
        self.pripoj(&p.text())
    }

    /// Na túto pozvánku sa už nepýtať.
    pub fn odmietni_ponuku(&self) -> Result<(), String> {
        let Some(p) = self.spolocna_pozvanka() else { return Ok(()) };
        std::fs::create_dir_all(&self.pamat)
            .and_then(|()| crate::pamat::vymen(&self.pamat.join(SUBOR_NIE), &p.odtlacok()))
            .map_err(|e| format!("Nepodarilo sa zapamätať ({e})."))
    }

    /// Program dostal nové označenie, lebo to isté používa skopírovaný počítač.
    pub fn nove_oznacenie(&mut self, zariadenie: &str) {
        self.zariadenie = zariadenie.into();
        if let Some(k) = &mut self.klient {
            k.nova_totoznost(zariadenie);
        }
    }

    /// Človek chce zosúladiť hneď: nečaká sa na odstup ani po chybe.
    pub fn teraz(&mut self) {
        (self.posledne, self.hned) = (None, true);
        if let Some(k) = &mut self.klient {
            k.skus_znova();
        }
    }

    /// Ďalšie kolo hneď za týmto; odstup medzi zápismi toho istého záznamu platí.
    pub fn hned_dalsie(&mut self) {
        self.posledne = None;
    }

    fn smie_zacat(&self) -> Result<(), String> {
        let bezi = self.bezi.is_some() || self.zapnuta();
        if bezi { Err("Synchronizácia je už zapnutá.".into()) } else { Ok(()) }
    }

    /// Zabudne tajomstvo. Údaje v počítači aj na serveri ostanú.
    pub fn odpoj(&mut self) -> Result<(), String> {
        if self.bezi.is_some() {
            return Err("Synchronizácia práve prebieha, skús to o chvíľu.".into());
        }
        (self.tajne.zmaz)(&self.priecinok, TAJNE).map_err(|e| format!("Nepodarilo sa vypnúť ({e})."))?;
        let _ = std::fs::remove_file(self.pamat.join(SUBOR_STAVU));
        // kto sa už pripojil, má vlastnú kópiu; inú domácnosť v položke nechá
        if !self.nove && self.pripojenie.is_some() && self.spolocna_pozvanka() == self.pripojenie {
            let _ = (self.spolocna.zmaz)();
        }
        (self.pripojenie, self.klient, self.nove, self.kolo) = (None, None, false, None);
        Ok(())
    }

    pub fn zmaz_vsetko(&mut self, teraz: i64) -> Result<(), String> {
        if self.klient.is_none() {
            return Err("Synchronizácia práve prebieha, skús to o chvíľu.".into());
        }
        self.spusti(Uloha::ZmazVsetko, teraz);
        Ok(())
    }

    /// Klient, keď práve nebeží volanie.
    pub fn klient(&mut self) -> Option<&mut Klient> {
        self.klient.as_mut()
    }

    /// Prostredie na zmeny klienta mimo volania služby.
    pub fn okolie(&self, teraz: i64) -> impl Okolie + use<> {
        Prostredie { teraz, subor: self.pamat.join(SUBOR_STAVU) }
    }

    fn spusti(&mut self, u: Uloha, teraz: i64) {
        let (Some(p), Some(mut k)) = (&self.pripojenie, self.klient.take()) else { return };
        let (siet, adresa) = (self.siet, p.adresa.clone());
        let mut o = Prostredie { teraz, subor: self.pamat.join(SUBOR_STAVU) };
        let _ = std::fs::create_dir_all(&self.pamat);
        self.posledne = Some(Instant::now());
        let vlakno = std::thread::Builder::new().name("vymena".into()).spawn(move || {
            let mut s = siet(&adresa);
            let v = match u {
                Uloha::Zaloz(kod) => Vysledok::Zalozenie(k.zaloz(s.as_mut(), &kod)),
                Uloha::Kolo { hned } => Vysledok::Kolo(k.kolo(s.as_mut(), &mut o, hned)),
                Uloha::ZmazVsetko => Vysledok::ZmazVsetko(k.zrus_domacnost(s.as_mut())),
            };
            (k, v)
        });
        self.bezi = vlakno.ok();
    }

    /// Spustí kolo, keď je čas. `okno` = človek sa práve vrátil do okna, `pokoj` = dlho v ňom nič nerobil.
    pub fn ak_treba(&mut self, teraz: i64, okno: bool, pokoj: bool) {
        let Some(k) = &self.klient else { return };
        if k.stoji(teraz) {
            return;
        }
        let po = if okno || k.treba_zapisat(teraz) {
            KOLO_SKOR
        } else if pokoj {
            KOLO_POKOJ
        } else {
            KOLO
        };
        if self.posledne.is_none_or(|p| p.elapsed() >= po) {
            let hned = std::mem::take(&mut self.hned);
            self.spusti(Uloha::Kolo { hned }, teraz);
        }
    }

    /// Výsledok volania, ktoré skončilo: či prišli nové údaje, a veta pre človeka.
    pub fn dokoncene(&mut self, teraz: i64) -> (bool, Option<String>) {
        let Some(b) = self.bezi.take_if(|b| b.is_finished()) else { return (false, None) };
        let Ok((k, v)) = b.join() else {
            // pád vlákna: pokračuje sa z uloženého stavu
            let stav =
                std::fs::read_to_string(self.pamat.join(SUBOR_STAVU)).ok().and_then(|t| Stav::citaj(&t));
            if let Some(p) = self.pripojenie.take() {
                self.zapni(p, stav.unwrap_or_default());
                self.posledne = Some(Instant::now());
            }
            return (false, None);
        };
        self.klient = Some(k);
        match v {
            Vysledok::Zalozenie(Zalozenie::Hotovo) => {
                self.posledne = None;
                (false, self.potvrdene())
            }
            Vysledok::Zalozenie(z) => {
                if let (Zalozenie::Neskor, Some(p)) = (z, &self.pripojenie) {
                    let _ = (self.tajne.uloz)(&self.priecinok, ZAKLADA, &p.text());
                }
                let _ = self.odpoj();
                let t = match z {
                    Zalozenie::ZlyKod => "Zakladací kód alebo adresa nesedí.",
                    Zalozenie::Plno => "Služba už má najviac domácností, novú nezaloží.",
                    _ => "Služba teraz neodpovedá. Skús to neskôr.",
                };
                (false, Some(t.into()))
            }
            Vysledok::ZmazVsetko(Zrusenie::Hotovo) => {
                let _ = self.odpoj();
                let t = "Na serveri je všetko zmazané a synchronizácia je vypnutá. Zašifrované údaje môžu v zálohe servera ostať ešte 7 dní.";
                (false, Some(t.into()))
            }
            Vysledok::ZmazVsetko(Zrusenie::Neznama) => {
                self.kolo = Some(Kolo::Zastavene(Zastavene::Neznama));
                let t =
                    "Server túto synchronizáciu nepozná, preto na ňom nič nezmazal. Údaje v počítači ostali.";
                (false, Some(t.into()))
            }
            Vysledok::ZmazVsetko(Zrusenie::Neskor) => {
                (false, Some("Služba teraz neodpovedá, na serveri sa nič nezmazalo. Skús to neskôr.".into()))
            }
            Vysledok::Kolo(k) => self.po_kole(k, teraz),
        }
    }

    fn po_kole(&mut self, k: Kolo, teraz: i64) -> (bool, Option<String>) {
        let predtym = self.kolo.replace(k);
        self.odmietnute = self.klient.as_ref().is_some_and(Klient::odmietnute);
        match k {
            Kolo::Hotovo | Kolo::Plna => {
                self.uspech = Some(teraz);
                let plna = k == Kolo::Plna && predtym != Some(k);
                let t = plna.then(|| "Na serveri už nie je miesto, nové zmeny sa neposielajú.".to_string());
                (true, self.potvrdene().or(t))
            }
            Kolo::Zastavene(Zastavene::Neznama) if self.nove => {
                let _ = self.odpoj();
                (false, Some("Služba tento kód nepozná. Skontroluj pozvánku.".into()))
            }
            Kolo::Zastavene(z) if predtym != Some(k) => {
                let t = match z {
                    Zastavene::Neznama => "Server túto synchronizáciu už nepozná, preto sa zastavila.",
                    Zastavene::Zrusena => "Synchronizácia bola zrušená, preto sa zastavila.",
                };
                (false, Some(format!("{t} Údaje v počítači ostali.")))
            }
            _ => (false, None),
        }
    }

    /// Služba tajomstvo pozná: odteraz sa pamätá.
    fn potvrdene(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.nove) {
            return None;
        }
        let t = self.pripojenie.as_ref().map(Pripojenie::text)?;
        // bez položky sa druhý program pripojí pozvánkou
        let _ = (self.spolocna.uloz)(&t);
        Some(match (self.tajne.uloz)(&self.priecinok, TAJNE, &t) {
            Ok(()) => {
                let _ = (self.tajne.zmaz)(&self.priecinok, ZAKLADA);
                "Synchronizácia je zapnutá.".into()
            }
            Err(e) => {
                format!("Synchronizácia beží, ale po zatvorení programu sa vypne: kód sa neuložil ({e}).")
            }
        })
    }

    /// Program sa zatvára: posledné zmeny sa ešte pošlú, najviac za `najdlhsie`.
    pub fn zatvor(&mut self, teraz: i64, najdlhsie: Duration) {
        let zaciatok = Instant::now();
        let cakaj = |v: &mut Vymena| {
            while v.bezi.as_ref().is_some_and(|b| !b.is_finished()) && zaciatok.elapsed() < najdlhsie {
                std::thread::sleep(Duration::from_millis(20));
            }
            v.dokoncene(teraz);
        };
        cakaj(self);
        if !self.nove && self.klient.as_ref().is_some_and(|k| k.zastavene().is_none() && !k.odoslane()) {
            self.spusti(Uloha::Kolo { hned: true }, teraz);
            cakaj(self);
        }
    }
}
