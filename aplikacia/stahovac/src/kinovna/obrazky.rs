//! **Plagáty a obrázky Kinovne.** Sťahujú sa len tie, ktoré sú práve vidieť, najviac dva naraz, a ostanú na disku so
//! stropom veľkosti. Nový zoznam nahrádza predošlý: čo už na obrazovke nie je, sa nesťahuje.

use super::rozmer::rozmer;
use super::strazca::{PrenosSoStrazcom, Strazca};
use super::vlakno::prenos;
use crate::pracovnik::uprac_subory;
use lyra_s3::obrazky::{vyber_sirku, vyber_sirku_pozadia};
use lyra_s3::{Chyba, Klient, Tokeny, UlozenieTokenov};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

pub const PRIECINOK: &str = "kinovna-obrazky";
const NAJVIAC_NA_DISKU: u64 = 300 << 20;
/// Obrázok väčší než toto sa neuloží: zmenšený plagát má desiatky kB, pozadie na celú šírku stovky. Server, ktorý
/// zmenšovať nevie, posiela pôvodnú veľkosť.
const NAJVIAC_PLAGATU: usize = 1 << 20;
const NAJVIAC_POZADIA: usize = 3 << 20;
/// Najviac bodov obrázka; v okne ich každý zaberie štyri bajty.
const NAJVIAC_BODOV: u64 = 16_000_000;
/// Najviac spojení naraz.
const SPOJENI: usize = 2;
/// Po toľkých stiahnutých sa skontroluje miesto.
const UPRATAT_PO: u32 = 100;
/// Obrázok, ktorý server nedal, sa znova pýta najskôr po tomto čase; po výpadku siete čakajú všetky.
const ZNOVA: Duration = Duration::from_secs(3600);
const VYPADOK: Duration = Duration::from_secs(60);
/// Odmietnutý token sa kvôli obrázkom obnoví najviac raz za tento čas; potom je zlý obrázok, nie token.
const TOKEN_ZNOVA: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tvar {
    Plagat,
    /// záber dielu alebo pozadie na šírku na kartu
    Siroky,
    /// pozadie podrobností
    Pozadie,
}

impl Tvar {
    /// Koľko bodov na šírku stačí na obrazovku.
    fn sirka(self) -> usize {
        match self {
            Tvar::Plagat => 320,
            Tvar::Siroky => 480,
            Tvar::Pozadie => 1280,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ZiadostObrazka {
    /// bez podpisu
    pub adresa: String,
    pub tvar: Tvar,
}

/// S čím sa dá pýtať: platí do `dokedy`.
#[derive(Clone)]
pub struct Pristup {
    pub server: String,
    pub token: String,
    pub dokedy: Instant,
    /// šírky, ktoré server ponúka; prázdne = len pôvodná veľkosť
    pub sirky: Vec<u32>,
}

#[derive(Default)]
struct Fronta {
    caka: VecDeque<ZiadostObrazka>,
    bezi: Vec<ZiadostObrazka>,
    nepodarene: HashMap<ZiadostObrazka, Instant>,
    pristup: Option<Pristup>,
    vypadok: Option<Instant>,
    /// kedy server naposledy odmietol token
    odmietnuty: Option<Instant>,
    stiahnutych: u32,
    /// zvýši sa odpojením; čo sa vtedy ešte sťahovalo, sa už neuloží
    odpojeni: u32,
    koniec: bool,
}

impl Fronta {
    fn plati_pristup(&self) -> bool {
        self.pristup.as_ref().is_some_and(|p| p.dokedy > Instant::now())
    }

    fn stoji(&self) -> bool {
        self.vypadok.is_some_and(|v| v.elapsed() < VYPADOK)
    }
}

type Spolocne = Arc<(Mutex<Fronta>, Condvar)>;

fn zamok(s: &Spolocne) -> MutexGuard<'_, Fronta> {
    s.0.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Obrazky {
    spolocne: Spolocne,
    priecinok: PathBuf,
    vlakna: Mutex<Vec<JoinHandle<()>>>,
}

impl std::fmt::Debug for Obrazky {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Obrazky")
    }
}

/// Čo vlákna obrázkov potrebujú od Kinovny.
pub struct Okolie {
    pub strazca: Arc<Strazca>,
    /// nový obrázok je na disku
    pub hotovo: Arc<dyn Fn() + Send + Sync>,
    /// treba prístup; `true` = doterajší token server odmietol
    pub treba_pristup: Arc<dyn Fn(bool) + Send + Sync>,
}

impl Obrazky {
    pub fn spusti(pamat: &Path, o: &Okolie) -> Obrazky {
        let spolocne = Spolocne::default();
        let priecinok = pamat.join(PRIECINOK);
        let vlakna = (0..SPOJENI).filter_map(|i| {
            let v = Vlakno {
                spolocne: spolocne.clone(),
                priecinok: priecinok.clone(),
                strazca: o.strazca.clone(),
                hotovo: o.hotovo.clone(),
                treba_pristup: o.treba_pristup.clone(),
                klient: None,
            };
            std::thread::Builder::new().name(format!("kinovna-obrazky-{i}")).spawn(move || v.bez()).ok()
        });
        let vlakna = Mutex::new(vlakna.collect());
        Obrazky { spolocne, priecinok, vlakna }
    }

    fn subor(&self, z: &ZiadostObrazka) -> PathBuf {
        subor(&self.priecinok, z)
    }

    /// Obrázok z disku; `Err` = ešte tam nie je.
    pub fn z_disku(&self, z: &ZiadostObrazka) -> io::Result<Vec<u8>> {
        let c = self.subor(z);
        let b = std::fs::read(&c)?;
        // pri plnom priečinku odchádzajú najdlhšie nepoužité
        let teraz = SystemTime::now();
        let stary = |m: SystemTime| teraz.duration_since(m).is_ok_and(|d| d.as_secs() > 86_400);
        if std::fs::metadata(&c).and_then(|m| m.modified()).is_ok_and(stary) {
            let _ = std::fs::File::options().write(true).open(&c).and_then(|f| f.set_modified(teraz));
        }
        Ok(b)
    }

    /// Čo treba stiahnuť, namiesto predošlého zoznamu.
    pub fn nastav(&self, v: Vec<ZiadostObrazka>) {
        let mut f = zamok(&self.spolocne);
        f.nepodarene.retain(|_, kedy| kedy.elapsed() < ZNOVA);
        f.caka = v.into_iter().filter(|z| !f.bezi.contains(z) && !f.nepodarene.contains_key(z)).collect();
        if f.caka.is_empty() || f.stoji() {
            f.caka.clear();
            return;
        }
        self.spolocne.1.notify_all();
    }

    /// Pridá obrázok na začiatok (pozadie otvoreného titulu).
    pub fn pridaj(&self, z: ZiadostObrazka) {
        let mut f = zamok(&self.spolocne);
        if !f.stoji() && !f.caka.contains(&z) && !f.bezi.contains(&z) && !f.nepodarene.contains_key(&z) {
            f.caka.push_front(z);
            self.spolocne.1.notify_all();
        }
    }

    /// Obrázok sa ešte môže podariť (nečaká sa naň zbytočne).
    pub fn caka(&self, z: &ZiadostObrazka) -> bool {
        let f = zamok(&self.spolocne);
        f.caka.contains(z) || f.bezi.contains(z)
    }

    /// Nový prístup; `None` = server ho nedal, čakajúce obrázky sa vzdajú.
    pub fn nastav_pristup(&self, p: Option<Pristup>) {
        let mut f = zamok(&self.spolocne);
        if p.is_none() {
            f.caka.clear();
            f.vypadok = Some(Instant::now());
        }
        f.pristup = p;
        self.spolocne.1.notify_all();
    }

    /// Odhlásenie: obrázky patria serveru, ktorý už program nepozná.
    pub fn vymaz(&self) {
        self.nastav_pristup(None);
        let mut f = zamok(&self.spolocne);
        f.vypadok = None;
        f.odpojeni += 1;
        let _ = std::fs::remove_dir_all(&self.priecinok);
    }

    pub fn ukonci(&self, dokedy: Instant) {
        zamok(&self.spolocne).koniec = true;
        self.spolocne.1.notify_all();
        for v in self.vlakna.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
            while !v.is_finished() && Instant::now() < dokedy {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

fn subor(priecinok: &Path, z: &ZiadostObrazka) -> PathBuf {
    let kluc = format!("{}#{}", z.adresa, z.tvar.sirka());
    priecinok.join(format!("{:016x}.obr", lyra_stiahnutie::plan::fnv1a(kluc.as_bytes())))
}

/// Token len na čítanie: obnoviť ho smie jediný klient, vlákno Kinovny.
struct LenToken(String);

impl UlozenieTokenov for LenToken {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        Ok(Some(Tokeny { pristupovy: self.0.clone(), ..Tokeny::default() }))
    }
    fn uloz(&mut self, _: &Tokeny) -> io::Result<()> {
        Err(io::Error::other("len na čítanie"))
    }
    fn zmaz(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Vlakno {
    spolocne: Spolocne,
    priecinok: PathBuf,
    strazca: Arc<Strazca>,
    hotovo: Arc<dyn Fn() + Send + Sync>,
    treba_pristup: Arc<dyn Fn(bool) + Send + Sync>,
    /// klient pre token, s ktorým vznikol
    klient: Option<(String, Klient)>,
}

impl Vlakno {
    fn bez(mut self) {
        uprac_subory(&self.priecinok, NAJVIAC_NA_DISKU);
        while let Some((z, p)) = self.dalsi() {
            let r = self.stiahni(&z, &p);
            let mut f = zamok(&self.spolocne);
            f.bezi.retain(|x| *x != z);
            let mut upratat = false;
            match r {
                Ok(()) => {
                    f.stiahnutych += 1;
                    upratat = f.stiahnutych.is_multiple_of(UPRATAT_PO);
                }
                Err(e) if matches!(e.stav(), Some(401 | 403)) => {
                    let iny = f.pristup.as_ref().is_some_and(|x| x.token != p.token);
                    if !iny && f.odmietnuty.is_some_and(|o| o.elapsed() < TOKEN_ZNOVA) {
                        f.nepodarene.insert(z, Instant::now());
                        continue;
                    }
                    f.caka.push_front(z);
                    if !iny {
                        (f.odmietnuty, f.pristup) = (Some(Instant::now()), None);
                        drop(f);
                        (self.treba_pristup)(true);
                    }
                    continue;
                }
                Err(Chyba::Siet { .. } | Chyba::Odlozene(_)) => {
                    f.vypadok = Some(Instant::now());
                    f.caka.clear();
                    continue;
                }
                Err(_) => {
                    f.nepodarene.insert(z, Instant::now());
                }
            }
            drop(f);
            if upratat {
                uprac_subory(&self.priecinok, NAJVIAC_NA_DISKU);
            }
            (self.hotovo)();
        }
    }

    /// Počká na prácu aj na prístup; `None` = program končí.
    fn dalsi(&self) -> Option<(ZiadostObrazka, Pristup)> {
        let mut f = zamok(&self.spolocne);
        let mut pytane = false;
        loop {
            if f.koniec {
                return None;
            }
            if !f.caka.is_empty() {
                if f.plati_pristup()
                    && let (Some(z), Some(p)) = (f.caka.pop_front(), f.pristup.clone())
                {
                    f.bezi.push(z.clone());
                    return Some((z, p));
                }
                if !std::mem::replace(&mut pytane, true) {
                    drop(f);
                    (self.treba_pristup)(false);
                    f = zamok(&self.spolocne);
                    continue;
                }
            }
            f = self.spolocne.1.wait(f).unwrap_or_else(PoisonError::into_inner);
            pytane &= !f.caka.is_empty();
        }
    }

    fn stiahni(&mut self, z: &ZiadostObrazka, p: &Pristup) -> Result<(), Chyba> {
        let c = subor(&self.priecinok, z);
        // dosťahoval sa práve vtedy, keď si ho stránka pýtala znova
        if c.exists() {
            return Ok(());
        }
        if self.klient.as_ref().is_none_or(|(t, _)| *t != p.token) {
            let prenos = PrenosSoStrazcom { vnutro: prenos(&p.server), strazca: self.strazca.clone() };
            let k = Klient::novy(&p.server, Box::new(prenos), Box::new(LenToken(p.token.clone())))?;
            self.klient = Some((p.token.clone(), k));
        }
        let Some((_, k)) = &mut self.klient else { return Err(Chyba::Nesparovane) };
        let sirka = match z.tvar {
            Tvar::Pozadie => vyber_sirku_pozadia(&p.sirky, z.tvar.sirka()),
            _ => vyber_sirku(&p.sirky, z.tvar.sirka()),
        };
        let odpojeni = zamok(&self.spolocne).odpojeni;
        let url = k.adresa_obrazka(&z.adresa, sirka)?;
        let zmenseny = sirka.is_some() && z.tvar != Tvar::Pozadie;
        let b = k.otvor_s_tokenom(&url)?.cele(if zmenseny { NAJVIAC_PLAGATU } else { NAJVIAC_POZADIA })?;
        let bodov = rozmer(&b).map_or(0, |(s, v)| u64::from(s) * u64::from(v));
        if !(1..=NAJVIAC_BODOV).contains(&bodov) {
            return Err(Chyba::Odpoved("obrázok je priveľký alebo to nie je obrázok".into()));
        }
        let f = zamok(&self.spolocne);
        if f.odpojeni != odpojeni {
            return Err(Chyba::Nesparovane);
        }
        let nove = c.with_extension("nove");
        // bez miesta na disku sa obrázok neukáže, program ide ďalej
        let _ = std::fs::create_dir_all(&self.priecinok);
        std::fs::write(&nove, b).and_then(|()| std::fs::rename(&nove, &c)).map_err(Chyba::Ulozenie)
    }
}
