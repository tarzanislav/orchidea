//! **Zdroje pre prehrávač:** z odkazu na film, diel, stanicu, reláciu z archívu alebo stiahnutý súbor urobí [`Dielo`],
//! ktoré prehrávač otvorí. Adresa ani heslo motor neopustia. Odkazy vybavuje [`crate::riadenie`], volá sa
//! [`crate::hostitel::Hostitel::otvor`].
//!
//! - **Jedno spojenie na účet:** kým dielo zo siete trvá, rad sťahovaní jeho účet nepoužíva ([`crate::rad::Rad::vyhrad`]).
//!   Aj nové otvorenie toho istého diela počká, kým vlákno predošlého spojenie naozaj zavrie.
//! - Čítanie zo siete beží vo vlastnom vlákne ([`lyra_prud::Otvaranie`]) a číta dopredu; prehrávač naň nečaká. Čaká
//!   len pri otvorení, a to sa dá prerušiť ([`Pozeranie::prerus`]).
//! - **Jazyk zvuku** podľa poradia v Nastaveniach: vybraná stopa je označená ako predvolená. Keď má každý jazyk vlastný
//!   prúd (HLS), prehrávač vidí všetky, číta sa však len jeden; iný sa zvolí novým otvorením ([`Otvor`]).

mod siet;
mod stopy;
mod titulky;
mod zvuky;

use orchidea_media::kontajner::Kontajner;
use orchidea_tvprogram::Relacia;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub(crate) use siet::{Archiv, Otvarac, ZRUSENE, film, overenie, pockaj, relacia, stanica};
pub use stopy::{meno_jazyka, meno_zvuku};
pub use titulky::{KedyTitulky, titulky_k_zvuku};
pub use zvuky::uprednostni;

/// Prečo sa dielo nedá otvoriť, slovami pre človeka a bez adresy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChybaZdroja {
    pub text: String,
    /// o chvíľu to môže vyjsť; inak ďalší pokus len zaťaží server
    pub znova: bool,
}

/// Otvorí dielo od začiatku. `Some` = index stopy zvuku, ktorú si človek vybral, v `stopy()` predošlého otvorenia.
/// Volá sa aj opakovane (zmena stopy alebo zvukového výstupu), vždy až po zániku predošlého kontajnera. Čaká na server,
/// preto len z vlákna prehrávača.
pub type Otvor = Box<dyn Fn(Option<usize>) -> Result<Box<dyn Kontajner>, ChybaZdroja> + Send>;

pub enum Zdroj {
    /// súbor na disku; prehrávač si ho otvorí sám a obalí cez [`uprednostni`]
    Subor(PathBuf),
    /// film, diel alebo relácia z archívu; vždy len jedno spojenie
    Siet(Otvor),
    /// živá stanica: jedno spojenie, bez posunu a bez konca
    Zive(Otvor),
}

impl std::fmt::Debug for Zdroj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Zdroj::Subor(_) => "Subor",
            Zdroj::Siet(_) => "Siet",
            Zdroj::Zive(_) => "Zive",
        })
    }
}

/// Od, do v milisekundách od začiatku diela.
pub type Usek = (u64, u64);

type Dopln = dyn FnOnce(&mut Dielo, &dyn Fn() -> bool) -> Result<(), ChybaZdroja> + Send;

/// Posledný krok otvorenia, ktorý smie čakať na server ([`Dielo::priprav`]).
pub struct Priprava(Box<Dopln>);

impl std::fmt::Debug for Priprava {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Priprava")
    }
}

impl Priprava {
    pub(crate) fn nova(
        f: impl FnOnce(&mut Dielo, &dyn Fn() -> bool) -> Result<(), ChybaZdroja> + Send + 'static,
    ) -> Priprava {
        Priprava(Box::new(f))
    }
}

/// Séria, číslo a názov dielu tak, ako ich ukazuje prehrávač.
pub(crate) fn podnazov_dielu(seria: u32, cislo: Option<u32>, meno: &str) -> Option<String> {
    let cislo = cislo.map(|c| format!("{seria}. séria, {c}. diel"));
    let meno = Some(meno.trim().to_string()).filter(|m| !m.is_empty());
    let casti: Vec<String> = [cislo, meno].into_iter().flatten().collect();
    (!casti.is_empty()).then(|| casti.join(" · "))
}

/// Diel seriálu hneď pred týmto alebo po ňom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sused {
    /// séria, číslo a názov dielu
    pub nazov: String,
    /// odkaz pre [`crate::hostitel::Hostitel::otvor`]
    pub co: String,
}

/// Či to, čo si prehrávač pripravil vopred, ešte platí. Každá zmena toho, čo má hrať potom, vydá nové číslo.
#[derive(Debug, Clone, Default)]
pub struct Platnost {
    teraz: Arc<AtomicU64>,
    moja: u64,
}

impl Platnost {
    pub fn plati(&self) -> bool {
        self.teraz.load(Ordering::SeqCst) == self.moja
    }

    pub(crate) fn nova(teraz: &Arc<AtomicU64>) -> Platnost {
        Platnost { teraz: teraz.clone(), moja: teraz.load(Ordering::SeqCst) }
    }
}

/// Komu povedať tón A nameraný v hudbe; `None` = nová skladba, ešte sa meria.
#[derive(Clone)]
pub struct HlasTonu(Arc<dyn Fn(Option<f32>) + Send + Sync>);

impl std::fmt::Debug for HlasTonu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HlasTonu")
    }
}

impl HlasTonu {
    pub fn novy(f: impl Fn(Option<f32>) + Send + Sync + 'static) -> HlasTonu {
        HlasTonu(Arc::new(f))
    }

    pub fn povedz(&self, hz: Option<f32>) {
        (self.0)(hz);
    }
}

/// Dielo je skladba z radu alebo rádio: čo k nemu prehrávač potrebuje navyše.
#[derive(Debug, Clone)]
pub struct HudbaDiela {
    /// vyrovnať hlasitosť a ladiť na 432 Hz
    pub vyrovnat: bool,
    pub ladenie: bool,
    /// hrá spolu so susednou skladbou toho istého albumu: hlasitosť má spoločnú
    pub album: bool,
    /// odkaz na to, čo príde potom; dá sa otvoriť vopred, rad sa tým nezmení. `None` = nič alebo sa to ešte nevie
    pub potom: Option<String>,
    /// pri diele otvorenom vopred: naozaj ešte v rade nasleduje?
    pub platnost: Platnost,
    pub ton_a: HlasTonu,
}

/// Čo prehrať.
#[derive(Debug)]
pub struct Dielo {
    /// odkaz, ktorý má vidieť stránka, keď sa čo hrať rozhodlo až pri otvorení (rad skladieb)
    pub co: Option<String>,
    pub nazov: String,
    pub podnazov: Option<String>,
    /// kde začať (od začiatku diela): kde človek naposledy skončil, pri relácii z archívu jej začiatok
    pub od_ms: u64,
    pub zdroj: Zdroj,
    /// jazyky zvuku od najžiadanejšieho
    pub jazyky: Vec<String>,
    /// kedy sa titulky zapnú samy, pozri [`titulky_k_zvuku`]
    pub titulky: KedyTitulky,
    /// na obrazovku so zapnutým HDR ho poslať bez prevodu
    pub na_hdr: bool,
    pub predosly: Option<Sused>,
    pub dalsi: Option<Sused>,
    /// úvod a záver, ktoré sa dajú preskočiť, keď ich pozná server; inak ich prehrávač hľadá v kapitolách
    pub uvod: Option<Usek>,
    pub zaver: Option<Usek>,
    /// odkaz, ktorý prehrávač po konci alebo po chybe pustí sám, bez stránky (rad skladieb)
    pub po_konci: Option<String>,
    pub po_chybe: Option<String>,
    pub hudba: Option<HudbaDiela>,
    pub pozeranie: Pozeranie,
    pub(crate) priprav: Option<Priprava>,
}

impl Dielo {
    /// Súbor z disku, o ktorom program nič nevie; miesto sa pri ňom nepamätá.
    pub fn zo_suboru(cesta: PathBuf) -> Self {
        let nazov = cesta.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let co = Polozka { kluc: String::new(), titul: None, cast_ms: None, historia: None, zive_od: None };
        let pozeranie = Pozeranie { co, hlas: Arc::new(|_| ()), zrus: Arc::default(), titulky: None };
        Self {
            co: None,
            nazov,
            podnazov: None,
            od_ms: 0,
            zdroj: Zdroj::Subor(cesta),
            jazyky: Vec::new(),
            titulky: KedyTitulky::default(),
            na_hdr: false,
            predosly: None,
            dalsi: None,
            uvod: None,
            zaver: None,
            po_konci: None,
            po_chybe: None,
            hudba: None,
            pozeranie,
            priprav: None,
        }
    }

    /// Doplní, čo pred prehratím vie povedať len server (plán prehrávania, miesto, kde divák skončil). Čaká, kým `plati`
    /// vracia `true`.
    pub(crate) fn priprav(mut self, plati: &dyn Fn() -> bool) -> Result<Self, ChybaZdroja> {
        match self.priprav.take() {
            Some(Priprava(f)) => f(&mut self, plati).map(|()| self),
            None => Ok(self),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chvila {
    /// hrá sa; stačí raz za minútu
    Hra,
    /// človek sa posunul a film odtiaľ hrá ďalej
    Posun,
    /// pozastavené, zastavené alebo dohrané
    Stoji,
}

/// O akú položku ide a kde v nej sa práve je.
#[derive(Debug, Clone)]
pub struct KdeSom {
    pub co: Polozka,
    pub poloha_ms: u64,
    pub trvanie_ms: Option<u64>,
    pub chvila: Chvila,
}

#[derive(Debug, Clone)]
pub struct Polozka {
    /// kľúč pre [`crate::miesta`]
    pub kluc: String,
    /// film alebo časť seriálu, keď sa dá rozpoznať
    pub titul: Option<Relacia>,
    /// relácia z archívu má pred sebou aj za sebou kus vysielania: odkiaľ pokiaľ naozaj je
    pub cast_ms: Option<(u64, u64)>,
    /// kľúč filmu, seriálu alebo stanice pre Históriu
    pub historia: Option<String>,
    /// živá stanica miesto nemá, do Histórie ide podľa toho, kedy sa pustila
    pub zive_od: Option<i64>,
}

pub(crate) type Hlas = Arc<dyn Fn(KdeSom) + Send + Sync>;

/// Drží ho ten, kto dielo prehráva. Keď zanikne, sťahovanie z toho istého účtu môže pokračovať.
pub struct Pozeranie {
    pub co: Polozka,
    pub(crate) hlas: Hlas,
    pub(crate) zrus: Arc<AtomicBool>,
    /// dostane index titulkov, ktoré si človek vybral
    pub(crate) titulky: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

impl std::fmt::Debug for Pozeranie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pozeranie")
    }
}

impl Pozeranie {
    /// Ohlási miesto; program si ho zapamätá, po 90 % je titul pozretý. Pri živej stanici je poloha ľubovoľná, hlásenie
    /// znamená len, že sa ešte pozerá. Nečaká.
    pub fn miesto(&self, poloha_ms: u64, trvanie_ms: Option<u64>, chvila: Chvila) {
        (self.hlas)(KdeSom { co: self.co.clone(), poloha_ms, trvanie_ms, chvila });
    }

    /// Človek si vybral titulky (index v `stopy()`). Zdroj ich možno musí najprv stiahnuť. Nečaká.
    pub fn titulky(&self, stopa: usize) {
        if let Some(f) = &self.titulky {
            f(stopa);
        }
    }

    /// Preruší otváranie, ktoré práve čaká na server. Treba pred zastavením prehrávača, inak by naň čakal aj ten.
    pub fn prerus(&self) {
        self.zrus.store(true, Ordering::SeqCst);
    }
}

impl Drop for Pozeranie {
    fn drop(&mut self) {
        self.prerus();
    }
}
