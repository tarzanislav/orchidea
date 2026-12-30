//! **Kinovna:** súkromný server s filmami a seriálmi, ku ktorému má divák účet. Jeden zoznam titulov
//! ([`lyra_s3::ZoznamTitulov`] – celý raz, potom jedna požiadavka denne) slúži značkám „Máš v Kinovni“ v TV programe
//! aj karte Kinovne; prezeranie, hľadanie a filtre sú z neho celé v tomto počítači.
//!
//! - [`vlakno`] – jediný klient servera, povely vybavuje po jednom; podrobnosti sa pýtajú až po otvorení titulu a ostanú
//!   na disku ([`pamat`]),
//! - [`strazca`] – počty požiadaviek, denné stropy a odstup po odmietnutí a po chybe,
//! - [`plany`] – plány prehrávania v rade: server robí len tie, na ktoré ešte niekto čaká,
//! - [`obrazky`] – plagáty toho, čo je vidieť, najviac dve spojenia,
//! - [`karta`] – čo program o Kinovni vie, [`vyber`] – prezeranie knižnice, [`znacky`] – porovnanie s TV programom,
//! - [`film`] – dielo pre prehrávač a hlásenie miesta serveru.
//!
//! Adresa servera a tokeny sú v tajných údajoch ([`crate::tajne`]), ostatné v priečinku `pamat` programu. Do denníka ani
//! hlásení nejdú názvy titulov, adresa ani tokeny.

pub mod film;
pub mod karta;
mod kluc;
mod obrazky;
mod pamat;
mod plany;
mod rozmer;
mod strazca;
mod vlakno;
pub mod vyber;
mod znacky;

use crate::tajne::UloziskoTajnych;
use karta::{Co, Karta, Znacka};
pub use kluc::Kluc;
use lyra_s3::ZapnuteTituly;
use obrazky::{Obrazky, Okolie};
pub use obrazky::{Tvar, ZiadostObrazka};
use orchidea_media::json::Json;
use orchidea_tvprogram::Titul;
use std::net::IpAddr;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use strazca::Strazca;
pub use vlakno::UpravaZoznamu;
use vlakno::{Povel, Vlakno};
pub use znacky::Hladac;

/// Zoznam titulov v priečinku `pamat`.
pub const SUBOR: &str = "kinovna-tituly.txt";

/// Čo o Kinovni vidí riadenie.
#[derive(Clone, Default)]
pub struct StavKinovny {
    /// meno servera bez cesty (len na obrazovku)
    pub server: Option<String>,
    pub sparovana: bool,
    /// kód na potvrdenie na serveri a dokedy platí (UTC s)
    pub kod: Option<String>,
    pub kod_do: i64,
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

/// Spoločné pre riadenie a vlákno.
#[derive(Default)]
struct Spolocne {
    stav: StavKinovny,
    karta: Karta,
    zmena: bool,
}

/// Bežiaca Kinovna. Zánik vlákno ukončí a rozpracovaný zoznam uloží.
pub struct Kinovna {
    posli: Sender<Povel>,
    spolocne: Arc<Mutex<Spolocne>>,
    strazca: Arc<Strazca>,
    obrazky: Arc<Obrazky>,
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
        let spolocne = Arc::<Mutex<Spolocne>>::default();
        let (posli, prijmi) = channel();
        let pamat = priecinok.join("pamat");
        let strazca = Strazca::novy(pamat.join(strazca::SUBOR));
        let (s, z, p) = (spolocne.clone(), zobud.clone(), posli.clone());
        let okolie = Okolie {
            strazca: strazca.clone(),
            hotovo: Arc::new(move || {
                s.lock().unwrap_or_else(PoisonError::into_inner).zmena = true;
                z();
            }),
            treba_pristup: Arc::new(move |odmietnuty| drop(p.send(Povel::Pristup(odmietnuty)))),
        };
        let obrazky = Arc::new(Obrazky::spusti(&pamat, &okolie));
        let v = Vlakno::nove(
            priecinok.to_path_buf(),
            tajne,
            zapnute,
            zobud,
            spolocne.clone(),
            strazca.clone(),
            obrazky.clone(),
        );
        let vlakno = std::thread::Builder::new().name("kinovna".into()).spawn(move || v.bez(&prijmi)).ok();
        Kinovna { posli, spolocne, strazca, obrazky, vlakno }
    }

    fn povel(&self, p: Povel) {
        let _ = self.posli.send(p);
    }

    pub fn stav(&self) -> StavKinovny {
        self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).stav.clone()
    }

    /// Čo o Kinovni program vie; volaný nesmie čakať.
    pub fn karta<R>(&self, f: impl FnOnce(&Karta) -> R) -> R {
        f(&self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).karta)
    }

    /// Zmenilo sa niečo od posledného opýtania?
    pub fn vezmi_zmenu(&self) -> bool {
        std::mem::take(&mut self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).zmena)
    }

    /// Veta pre človeka, ktorú ešte nevidel.
    pub fn vezmi_oznam(&self) -> Option<String> {
        self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).karta.oznam.take()
    }

    /// Počty dnešných požiadaviek na server podľa druhu.
    pub fn poziadavky(&self) -> Json {
        self.strazca.json()
    }

    /// Program si počty nevie zapísať, preto sa servera pýta menej.
    pub fn setri(&self) -> bool {
        self.strazca.nezapisatelne()
    }

    /// Vypýta kód na spárovanie; doterajší server platí, kým divák nový nepotvrdí.
    pub fn sparuj(&self, adresa: &str) -> Result<(), String> {
        let adresa = uprav_adresu(adresa)?;
        if nesifrovana_verejna(&adresa) {
            let t = "Spojenie s týmto serverom nie je šifrované, cestou ho môže niekto čítať. Ak to server vie, \
                     zadaj adresu s https://.";
            self.spolocne.lock().unwrap_or_else(PoisonError::into_inner).karta.oznam = Some(t.into());
        }
        self.povel(Povel::Sparuj(adresa));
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

    /// Človek otvoril kartu; od tejto chvíle sa zoznam obnovuje celý, aj keď sú značky vypnuté.
    pub fn otvorena_karta(&self) {
        self.povel(Povel::Karta);
    }

    /// Vypýta údaj, ak ho karta nemá alebo je starý; `znova` = človek chce čerstvý. Vráti, či sa pýta.
    pub fn ziadaj(&self, co: Co, znova: bool) -> bool {
        let plati_s = co.plati_s();
        self.ziadaj_mladsie(co, plati_s, znova)
    }

    /// Ako [`Self::ziadaj`], odpoveď však platí len `plati_s` sekúnd.
    pub fn ziadaj_mladsie(&self, co: Co, plati_s: i64, znova: bool) -> bool {
        let teraz = crate::system::teraz();
        let ziada = {
            let mut s = self.spolocne.lock().unwrap_or_else(PoisonError::into_inner);
            s.stav.sparovana && s.karta.ziada(&co, teraz, plati_s, znova)
        };
        if ziada {
            self.povel(Povel::Nacitaj(co, plati_s, znova));
        }
        ziada
    }

    /// Označenie platí hneď; keď ho server neprijme, vráti sa a človek dostane vetu.
    pub fn oznac(&self, id: &str, co: Znacka, ano: bool) {
        let predtym = {
            let mut s = self.spolocne.lock().unwrap_or_else(PoisonError::into_inner);
            let predtym = s.karta.udaje(id).cloned();
            s.karta.oznac(id, co, ano);
            s.zmena = true;
            predtym
        };
        self.povel(Povel::Oznac { id: id.into(), co, ano, predtym });
    }

    pub fn uprav_zoznam(&self, u: UpravaZoznamu) {
        self.povel(Povel::Zoznam(u));
    }

    /// Obrázky, ktoré sú na disku; ostatné sa začnú sťahovať namiesto predošlého zoznamu.
    pub fn obrazky(&self, v: Vec<(String, ZiadostObrazka)>) -> Vec<(String, Vec<u8>)> {
        let (mut hotove, mut chybaju) = (Vec::new(), Vec::new());
        for (id, z) in v {
            match self.obrazky.z_disku(&z) {
                Ok(b) => hotove.push((id, b)),
                Err(_) => chybaju.push(z),
            }
        }
        self.obrazky.nastav(chybaju);
        hotove
    }

    /// Jeden obrázok navyše (pozadie podrobností); druhá hodnota = ešte sa načítava.
    pub fn obrazok(&self, z: &ZiadostObrazka) -> (Option<Vec<u8>>, bool) {
        if let Ok(b) = self.obrazky.z_disku(z) {
            return (Some(b), false);
        }
        self.obrazky.pridaj(z.clone());
        (None, self.obrazky.caka(z))
    }

    /// Spojenie pre prehrávač.
    pub(crate) fn spojka(&self) -> film::Spojka {
        film::Spojka::nova(self.posli.clone(), self.strazca.clone())
    }

    /// Ukončí vlákna; na požiadavku, ktorá práve beží, počká najviac `najdlhsie`. Miesto vo filme sa ešte pošle.
    pub fn ukonci(&mut self, najdlhsie: Duration) {
        let dokedy = Instant::now() + najdlhsie;
        self.povel(Povel::Koniec);
        while self.vlakno.as_ref().is_some_and(|v| !v.is_finished()) && Instant::now() < dokedy {
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(v) = self.vlakno.take_if(|v| v.is_finished()) {
            let _ = v.join();
        }
        self.obrazky.ukonci(dokedy);
    }
}

impl Drop for Kinovna {
    fn drop(&mut self) {
        self.povel(Povel::Koniec);
        self.obrazky.ukonci(Instant::now());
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
    if meno_pocitaca(pocitac).is_empty() || pocitac.contains('@') {
        return Err("Skontroluj adresu servera Kinovny.".into());
    }
    let doma = je_doma(meno_pocitaca(pocitac));
    let schema = match schema.as_deref() {
        Some(s @ ("http" | "https")) => s,
        Some(_) => return Err("Adresa servera sa začína http:// alebo https://.".into()),
        None if doma => "http",
        None => "https",
    };
    Ok(format!("{schema}://{zvysok}"))
}

/// Bez portu a hranatých zátvoriek.
fn meno_pocitaca(pocitac: &str) -> &str {
    pocitac.rsplit_once(':').map_or(pocitac, |(m, _)| m).trim_matches(['[', ']'])
}

/// Je počítač v domácej sieti?
fn je_doma(meno: &str) -> bool {
    match meno.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !meno.contains('.') || meno.ends_with(".local") || meno.ends_with(".lan"),
    }
}

/// Token aj to, čo človek pozerá, by išlo internetom bez šifrovania.
fn nesifrovana_verejna(adresa: &str) -> bool {
    adresa.starts_with("http://") && !je_doma(meno_pocitaca(&meno_servera(adresa)))
}

/// Meno servera z adresy (bez schémy a cesty).
fn meno_servera(a: &str) -> String {
    a.split_once("://").map_or(a, |(_, z)| z).split('/').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod skusky {
    use super::*;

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
        for (a, ma_varovat) in [
            ("http://kinovna.example:8080/a", true),
            ("https://kinovna.example", false),
            ("http://192.168.1.20:8080", false),
            ("http://[fd00::1]:80", false),
            ("http://8.8.8.8", true),
            ("server", false),
        ] {
            assert_eq!(nesifrovana_verejna(&u(a).unwrap()), ma_varovat, "{a}");
        }
    }
}
