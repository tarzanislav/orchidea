//! **Hudba v počítači (karta LÝRA):** priečinky, ktoré človek vybral, knižnica skladieb, albumov a interpretov
//! a ich obaly.
//!
//! - [`vlakno`] – číta priečinky na pozadí s nízkou prednosťou; prvý raz všetko, potom len to, čo sa zmenilo,
//! - [`priecinky`] – čo v nich je, [`citanie`] – značky jedného súboru, [`index`] – uložené výsledky,
//! - [`albumy`] – zoskupenie do albumov, [`kniznica`] – hotová knižnica na prezeranie, radenie a hľadanie,
//! - [`rad`] – čo hrá a čo príde potom, [`moje`] – obľúbené, naposledy hrané, zoznamy a vlastné rádiá,
//! - [`obaly`] – zmenšené obaly na disku, [`text`] – abeceda a porovnávanie bez diakritiky,
//! - [`sledovanie`] – vo Windows povie, že do priečinka niečo pribudlo.
//!
//! Kým človek kartu neotvorí, nebeží nič. Potom sa priečinky skontrolujú najviac raz za [`KONTROLA_ZNOVA`], a to len
//! keď je karta otvorená; nové súbory vo Windows hneď. **Súbory človeka sa len čítajú.** Do denníka, hlásení ani chybových viet nejdú názvy
//! skladieb, mená ani cesty.

pub mod albumy;
pub mod citanie;
pub mod index;
pub mod kniznica;
pub mod moje;
pub mod obaly;
pub mod priecinky;
pub mod rad;
pub mod radio;
mod sledovanie;
pub mod text;
mod vlakno;

use kniznica::Kniznica;
use obaly::{Obaly, Tvar, ZiadostObalu};
use sledovanie::Sledovac;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use vlakno::{Povel, Vlakno};

/// Otvorená karta znova pozrie, či v priečinkoch niečo nepribudlo, najskôr po tomto čase.
const KONTROLA_ZNOVA: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StavPriecinka {
    pub cita: bool,
    pub nedostupny: bool,
}

/// Ako je na tom čítanie priečinkov.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StavCitania {
    pub cita: bool,
    pub hotovo: usize,
    /// `None` = súbory sa ešte len hľadajú
    pub celkom: Option<usize>,
    /// súbory, ktoré sa nedali prečítať
    pub preskocenych: usize,
    /// v poradí priečinkov
    pub priecinky: Vec<StavPriecinka>,
}

#[derive(Default)]
struct Spolocne {
    kniznica: Arc<Kniznica>,
    /// zvyšuje sa s každou novou knižnicou
    verzia: u64,
    stav: StavCitania,
    zmena: bool,
}

type Zdielane = Arc<Mutex<Spolocne>>;

fn zamok(s: &Zdielane) -> MutexGuard<'_, Spolocne> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hudba programu. Vlákna sa spustia až s prvým použitím.
pub struct Hudba {
    pamat: PathBuf,
    korene: Vec<PathBuf>,
    zobud: Arc<dyn Fn() + Send + Sync>,
    spolocne: Zdielane,
    /// čítanie, ktoré začalo s iným číslom, sa má skončiť
    kolo: Arc<AtomicU64>,
    posli: Option<Sender<Povel>>,
    vlakno: Option<JoinHandle<()>>,
    obaly: Option<Obaly>,
    kontrola: Option<Instant>,
    /// `Some(None)` = systém sledovať nevie
    sledovac: Option<Option<Sledovac>>,
}

impl std::fmt::Debug for Hudba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hudba({} priečinkov)", self.korene.len())
    }
}

impl Hudba {
    pub fn nova(pamat: &Path, korene: Vec<PathBuf>, zobud: Arc<dyn Fn() + Send + Sync>) -> Hudba {
        Hudba {
            pamat: pamat.to_path_buf(),
            korene,
            zobud,
            spolocne: Zdielane::default(),
            kolo: Arc::default(),
            posli: None,
            vlakno: None,
            obaly: None,
            kontrola: None,
            sledovac: None,
        }
    }

    pub fn korene(&self) -> &[PathBuf] {
        &self.korene
    }

    /// Knižnicu treba: prvý raz ju načíta. `prezera` = človek má kartu pred sebou, vtedy sa občas skontrolujú aj
    /// priečinky; kvôli samotnému hraniu sa disk nebudí.
    pub fn treba(&mut self, prezera: bool) {
        let skontrolovat = self.kontrola.is_none_or(|k| prezera && k.elapsed() >= KONTROLA_ZNOVA);
        if skontrolovat && !self.korene.is_empty() {
            self.skontroluj();
        }
        if prezera {
            self.sleduj();
        }
    }

    /// Karta je otvorená: nech sa nové súbory ukážu hneď.
    fn sleduj(&mut self) {
        let Some(posli) = self.posli.clone().filter(|_| !self.korene.is_empty() || self.sledovac.is_some())
        else {
            return;
        };
        let kolo = self.kolo.clone();
        let s = self.sledovac.get_or_insert_with(|| {
            Sledovac::novy(move || {
                let _ = posli.send(Povel::Skontroluj(kolo.load(Ordering::SeqCst)));
            })
        });
        if let Some(s) = s {
            s.drz(&self.korene);
        }
    }

    /// Pozrie, čo sa v priečinkoch zmenilo. Bežiace čítanie nepreruší.
    pub fn skontroluj(&mut self) {
        self.kontrola = Some(Instant::now());
        let p = match &self.posli {
            None => Povel::Priecinky(self.korene.clone(), self.kolo.load(Ordering::SeqCst)),
            Some(_) => Povel::Skontroluj(self.kolo.load(Ordering::SeqCst)),
        };
        self.povel(p);
    }

    fn povel(&mut self, p: Povel) {
        if self.posli.is_none() {
            let (tx, rx) = channel();
            let v = Vlakno::nove(&self.pamat, self.spolocne.clone(), self.kolo.clone(), self.zobud.clone());
            // kým sa načíta uložená knižnica, stránka má vedieť, že sa číta
            zamok(&self.spolocne).stav.cita = true;
            self.vlakno = std::thread::Builder::new().name("hudba".into()).spawn(move || v.bez(&rx)).ok();
            self.posli = Some(tx);
        }
        if let Some(posli) = &self.posli {
            let _ = posli.send(p);
        }
    }

    /// Pridá priečinok. Vnorený v inom sa nepridá, lebo ho už knižnica číta; naopak nadradený nahradí vnorené.
    pub fn pridaj_priecinok(&mut self, p: PathBuf) -> Result<(), String> {
        if !p.is_dir() {
            return Err("Tento priečinok sa nedá otvoriť.".into());
        }
        if self.korene.iter().any(|k| p.starts_with(k)) {
            return Err("Tento priečinok už v knižnici je.".into());
        }
        self.korene.retain(|k| !k.starts_with(&p));
        self.korene.push(p);
        self.zmenene_priecinky();
        Ok(())
    }

    pub fn odober_priecinok(&mut self, i: usize) {
        if i < self.korene.len() {
            self.korene.remove(i);
            self.zmenene_priecinky();
        }
    }

    fn zmenene_priecinky(&mut self) {
        let kolo = self.kolo.fetch_add(1, Ordering::SeqCst) + 1;
        self.kontrola = Some(Instant::now());
        {
            let mut s = zamok(&self.spolocne);
            (s.stav.cita, s.stav.hotovo, s.stav.celkom, s.zmena) = (true, 0, None, true);
            s.stav.priecinky = vec![StavPriecinka { cita: true, nedostupny: false }; self.korene.len()];
        }
        self.povel(Povel::Priecinky(self.korene.clone(), kolo));
    }

    /// Knižnica a jej poradové číslo.
    pub fn kniznica(&self) -> (Arc<Kniznica>, u64) {
        let s = zamok(&self.spolocne);
        (s.kniznica.clone(), s.verzia)
    }

    pub fn stav(&self) -> StavCitania {
        zamok(&self.spolocne).stav.clone()
    }

    /// Zmenilo sa niečo od posledného opýtania?
    pub fn vezmi_zmenu(&self) -> bool {
        std::mem::take(&mut zamok(&self.spolocne).zmena)
    }

    /// Obaly albumov, ktoré sú hotové. Zvyšné sa začnú robiť namiesto predošlých a po každom príde zmena.
    pub fn obaly(&mut self, v: Vec<(String, usize)>, tvar: Tvar) -> Vec<(String, Vec<u8>)> {
        let k = self.kniznica().0;
        let ziadost = |i: usize| {
            let zdroj = k.albumy.get(i)?.obal.clone()?;
            Some(ZiadostObalu { koren: k.koren(zdroj.koren)?.to_path_buf(), zdroj, tvar })
        };
        let v: Vec<_> = v.into_iter().filter_map(|(kluc, i)| Some((kluc, ziadost(i)?))).collect();
        if self.obaly.is_none() && v.is_empty() {
            return Vec::new();
        }
        let obaly = self.obaly.get_or_insert_with(|| {
            let (s, z) = (self.spolocne.clone(), self.zobud.clone());
            Obaly::spusti(
                &self.pamat,
                Arc::new(move || {
                    zamok(&s).zmena = true;
                    z();
                }),
            )
        });
        obaly.daj(v)
    }

    /// Ukončí vlákna; čo sa už prečítalo, sa ešte uloží.
    pub fn ukonci(&mut self, najdlhsie: Duration) {
        let dokedy = Instant::now() + najdlhsie;
        self.kolo.fetch_add(1, Ordering::SeqCst);
        // zavretý kanál vlákno ukončí; jeden koniec drží aj sledovanie priečinkov
        (self.posli, self.sledovac) = (None, None);
        if let Some(mut o) = self.obaly.take() {
            o.ukonci(dokedy);
        }
        while self.vlakno.as_ref().is_some_and(|v| !v.is_finished()) && Instant::now() < dokedy {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.vlakno = None;
    }
}

impl Drop for Hudba {
    fn drop(&mut self) {
        self.ukonci(Duration::ZERO);
    }
}

#[cfg(test)]
pub(crate) mod skusky;
