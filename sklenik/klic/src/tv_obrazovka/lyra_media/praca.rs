//! **H424 – LÝRA – Moje médiá: vlákno práce.** Jedno vlákno s nízkou prioritou robí všetko, čo čaká na úložisko
//! alebo počíta – hlavná slučka obrazovky nikdy nečaká na USB kľúč:
//!
//! - **pripojenie a prehľad zariadenia** ([`Uloha::PrehladZariadenia`]): oddiel sa pripojí **len na čítanie** (FAT,
//!   exFAT, NTFS, ext4 s `noload` – na cudzie zariadenie sa nezapíše ani bajt) do vlastného bodu behu pod
//!   [`KOREN`] a prejde sa raz ([`super::zdroje::prehladaj`]);
//! - **médiá v krabičke** ([`Uloha::PrehladKrabicky`], čítanie súborov z [`Odkial::Krabicka`]): dátový oddiel nosiča
//!   systému sa pripája len na čas čítania (zámok karty – ako všetko ostatné, čo na kartu siaha);
//! - **fotky**: celá fotka pre prehliadač (prednosť pred všetkým), rýchly náhľad z údajov fotoaparátu a ostrý
//!   náhľad dlaždice;
//! - **kópia skladby z krabičky do pamäte** ([`Uloha::Kopia`]) – prehrávač potom číta z tmpfs a karta nemusí byť
//!   pripojená celú skladbu.
//!
//! **Chladný systém:** vlákno beží, len kým je LÝRA otvorená, a pracuje len na to, čo je práve na obrazovke. Ostré
//! náhľady (jediná práca, ktorá zohrieva) robí až po [`POKOJ_PRED_OSTRYM`] bez klávesu a podľa teploty krabičky
//! ([`crate::plagaty::Teplo`] – cieľ tepelného strážcu): pod cieľom plynule, do 10 °C nad ním jeden za
//! [`ROZOSTUP_V_TEPLE`], vyššie stoja. Rýchle náhľady (pár milisekúnd) idú vždy – človek nikdy nepozerá na prázdnu
//! mriežku.
//!
//! Po zatvorení LÝRY vlákno dokončí rozrobenú úlohu, **odpojí všetko, čo pripojilo**, zmaže svoj priečinok v
//! `/run` (pamäť) a skončí; slučka obrazovky naň nečaká (zaseknuté čítanie umierajúceho kľúča nezdrží návrat).
//!
//! Súkromie: do denníka len počty a časy – nikdy mená súborov, priečinkov ani zariadení.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use orchidea_tv::lyra::ChybaFotky;
use orchidea_tv::s3::Plagat;
use orchidea_tv::texty::Jazyk;

use super::obrazky;
use super::zdroje::{CastPrehladu, Index, casti_kniznice, prehladaj};
use crate::s3::{OddielKarty, Otvorene};
use crate::sys;

/// Koreň bodov pripojenia a dočasných súborov LÝRY (tmpfs – nič na kartu ani do vnútornej pamäte).
pub const KOREN: &str = "/run/lyra";
/// Ostrý náhľad až po takom pokoji od posledného klávesu.
pub const POKOJ_PRED_OSTRYM: Duration = Duration::from_millis(400);
/// V teple (cieľ strážcu až cieľ + 10 °C) najviac jeden ostrý náhľad za tento čas.
pub const ROZOSTUP_V_TEPLE: Duration = Duration::from_millis(1500);
/// Nad cieľom + 10 °C ostré náhľady stoja; teplota sa pozrie znova po tomto čase.
const KONTROLA_HORUCAVY: Duration = Duration::from_secs(5);
/// O koľko nad cieľom strážcu sa ostré náhľady zastavia.
const NAD_CIELOM_STOP: f64 = 10.0;

/// Odkiaľ sa súbor číta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Odkial {
    /// úplná cesta na pripojenom zariadení
    Cesta(PathBuf),
    /// cesta na dátovom oddiele nosiča systému (pripojí sa len na čas čítania)
    Krabicka(PathBuf),
}

/// Prečo sa skladba z krabičky nedala pripraviť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaKopie {
    /// súbor sa nedá prečítať
    Necitatelna,
    /// na pamäť krabičky priveľká
    Privelka,
}

/// Úloha pre vlákno práce.
#[derive(Debug)]
pub enum Uloha {
    /// pripojiť oddiel `oddiel` (meno v `/dev`) a prehľadať ho
    PrehladZariadenia { miesto: u32, oddiel: String },
    /// prehľadať médiá v krabičke
    PrehladKrabicky { miesto: u32 },
    /// fotka `id` na celú obrazovku `rozmer` (obrazové body)
    Fotka { miesto: u32, id: u32, odkial: Odkial, rozmer: (usize, usize) },
    /// náhľad dlaždice `rozmer` (obrazové body): rýchly z údajov fotoaparátu alebo ostrý
    Nahlad { miesto: u32, id: u32, odkial: Odkial, rozmer: (usize, usize), ostry: bool },
    /// skladbu z krabičky skopírovať do pamäte (najviac `najviac` bajtov)
    Kopia { miesto: u32, id: u32, cesta: PathBuf, najviac: u64 },
    /// zariadenie odpojili – bod pripojenia uvoľniť
    Odpoj { bod: PathBuf },
}

impl Uloha {
    /// Poradie vybavenia (menšie skôr): na čo človek čaká, ide prvé.
    fn poradie(&self) -> u8 {
        match self {
            Uloha::Fotka { .. } | Uloha::Kopia { .. } => 0,
            Uloha::PrehladZariadenia { .. } | Uloha::PrehladKrabicky { .. } | Uloha::Odpoj { .. } => 1,
            Uloha::Nahlad { ostry: false, .. } => 2,
            Uloha::Nahlad { ostry: true, .. } => 3,
        }
    }

    fn je_ostry_nahlad(&self) -> bool {
        matches!(self, Uloha::Nahlad { ostry: true, .. })
    }

    /// Úloha číta z dátového oddielu nosiča systému (pod zámkom karty).
    fn z_krabicky(&self) -> bool {
        matches!(
            self,
            Uloha::PrehladKrabicky { .. }
                | Uloha::Kopia { .. }
                | Uloha::Fotka { odkial: Odkial::Krabicka(_), .. }
                | Uloha::Nahlad { odkial: Odkial::Krabicka(_), .. }
        )
    }

    /// Krátke čítanie z krabičky, po ktorom býva hneď ďalšie (mriežka rýchlych náhľadov) – karta ostane pripojená.
    fn drzi_kartu(&self) -> bool {
        matches!(self, Uloha::Nahlad { ostry: false, odkial: Odkial::Krabicka(_), .. })
    }
}

/// Výsledok práce pre slučku obrazovky.
#[derive(Debug)]
pub enum Vysledok {
    /// prehľad miesta: `index` = `None` znamená, že sa zariadenie nedá prečítať; `bod` = kde je pripojené
    Prehlad {
        miesto: u32,
        index: Option<Arc<Index>>,
        bod: Option<PathBuf>,
        ms: u64,
    },
    Fotka {
        miesto: u32,
        id: u32,
        obraz: Result<Plagat, ChybaFotky>,
    },
    /// `obraz` = `None`: rýchly náhľad súbor nemá, alebo sa fotka nedá dekódovať (ostrý)
    Nahlad {
        miesto: u32,
        id: u32,
        obraz: Option<Plagat>,
        ostry: bool,
    },
    Kopia {
        miesto: u32,
        id: u32,
        subor: Result<PathBuf, ChybaKopie>,
    },
}

struct Fronta {
    ulohy: VecDeque<Uloha>,
    koniec: bool,
    /// vlákno práve vykonáva úlohu
    pracuje: bool,
    /// posledný kláves – ostré náhľady až po pokoji
    cinnost: Instant,
}

impl Fronta {
    /// Úloha, ktorá je na rade: najmenšie poradie, pri rovnakom najstaršia.
    fn na_rade(&self) -> Option<usize> {
        self.ulohy.iter().enumerate().min_by_key(|(i, u)| (u.poradie(), *i)).map(|(i, _)| i)
    }
}

struct Spolocne {
    fronta: Mutex<Fronta>,
    zmena: Condvar,
    /// LÝRA sa zatvára – prehľad zariadenia sa preruší
    prerusit: AtomicBool,
}

/// Ako dlho ešte počkať s ostrým náhľadom: pokoj po klávese a teplota. `None` = môže ísť hneď.
/// `teplota` a `ciel` v °C (`None` = teplota sa nevie – bez obmedzenia), `od_ostreho` = čas od posledného ostrého.
pub fn cakanie_ostreho(
    od_klavesu: Duration,
    od_ostreho: Duration,
    teplota: Option<f64>,
    ciel: f64,
) -> Option<Duration> {
    if od_klavesu < POKOJ_PRED_OSTRYM {
        return Some(POKOJ_PRED_OSTRYM - od_klavesu);
    }
    match teplota {
        Some(t) if t >= ciel + NAD_CIELOM_STOP => Some(KONTROLA_HORUCAVY),
        Some(t) if t >= ciel && od_ostreho < ROZOSTUP_V_TEPLE => Some(ROZOSTUP_V_TEPLE - od_ostreho),
        _ => None,
    }
}

/// Počítadlo behov LÝRY v tomto procese – každý beh má vlastný priečinok pod [`KOREN`].
static BEH: AtomicU32 = AtomicU32::new(0);

/// Vlákno práce jedného otvorenia LÝRY.
pub struct Praca {
    spolocne: Arc<Spolocne>,
    pub vysledky: mpsc::Receiver<Vysledok>,
}

impl Praca {
    /// Spustí vlákno. `jazyk` = jazyk mien albumov médií v krabičke, `karta` = karta ORCHIDEA (nosič systému) –
    /// bez nej sa médiá v krabičke nečítajú.
    pub fn spusti(jazyk: Jazyk, karta: Option<OddielKarty>) -> std::io::Result<Praca> {
        Praca::spusti_s(jazyk, karta, crate::plagaty::Teplo::krabicky())
    }

    /// Ako [`Praca::spusti`] s daným teplomerom (skúšky bez merania teploty).
    pub fn spusti_s(
        jazyk: Jazyk,
        karta: Option<OddielKarty>,
        teplo: crate::plagaty::Teplo,
    ) -> std::io::Result<Praca> {
        let spolocne = Arc::new(Spolocne {
            fronta: Mutex::new(Fronta {
                ulohy: VecDeque::new(),
                koniec: false,
                pracuje: false,
                cinnost: Instant::now(),
            }),
            zmena: Condvar::new(),
            prerusit: AtomicBool::new(false),
        });
        let (tx, vysledky) = mpsc::channel();
        let koren =
            Path::new(KOREN).join(format!("{}-{}", std::process::id(), BEH.fetch_add(1, Ordering::Relaxed)));
        let s = Arc::clone(&spolocne);
        std::thread::Builder::new().name("lyra-praca".into()).spawn(move || {
            let _ = sys::nizka_priorita();
            uprac_stare(Path::new(KOREN), std::process::id());
            Vlakno::nove(s, tx, jazyk, koren, karta, teplo).bez();
        })?;
        Ok(Praca { spolocne, vysledky })
    }

    fn fronta(&self) -> std::sync::MutexGuard<'_, Fronta> {
        self.spolocne.fronta.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn pridaj(&self, u: Uloha) {
        self.fronta().ulohy.push_back(u);
        self.spolocne.zmena.notify_all();
    }

    /// Zruší čakajúce náhľady (na obrazovke sú iné fotky).
    pub fn zrus_nahlady(&self) {
        self.fronta().ulohy.retain(|u| !matches!(u, Uloha::Nahlad { .. }));
    }

    /// Zruší čakajúce fotky na celú obrazovku (človek listuje ďalej).
    pub fn zrus_fotky(&self) {
        self.fronta().ulohy.retain(|u| !matches!(u, Uloha::Fotka { .. }));
    }

    /// Kláves: ostré náhľady počkajú na pokoj.
    pub fn cinnost(&self) {
        self.fronta().cinnost = Instant::now();
    }

    /// Na niečom sa pracuje alebo je na rade úloha, ktorá nečaká na pokoj a chlad – slučka obrazovky si má chodiť
    /// po výsledky často.
    pub fn pracuje(&self) -> bool {
        let f = self.fronta();
        f.pracuje || f.ulohy.iter().any(|u| !u.je_ostry_nahlad())
    }

    /// Vo fronte čakajú už len ostré náhľady (na pokoj po klávese alebo na chlad) – po výsledky stačí chodiť zriedka.
    pub fn caka(&self) -> bool {
        !self.fronta().ulohy.is_empty()
    }
}

impl Drop for Praca {
    /// LÝRA sa zatvára: vlákno dokončí rozrobené, odpojí zariadenia a skončí samo.
    fn drop(&mut self) {
        self.spolocne.prerusit.store(true, Ordering::Relaxed);
        self.fronta().koniec = true;
        self.spolocne.zmena.notify_all();
    }
}

/// Priečinky predošlých procesov pod `koren` (krabička bežala a proces skončil bez upratania): odpojiť a zmazať.
/// Priečinky tohto procesu (`<pid>-<beh>`) ostávajú – patria behom, ktoré si po sebe upracú samy.
fn uprac_stare(koren: &Path, pid: u32) {
    let moj = format!("{pid}-");
    for e in std::fs::read_dir(koren).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(&moj) {
            continue;
        }
        uprac_beh(&e.path());
    }
}

/// Odpojí všetko pripojené v priečinku behu `beh` a zmaže ho (dočasné súbory sú v pamäti).
fn uprac_beh(beh: &Path) {
    for b in std::fs::read_dir(beh.join("zariadenia")).into_iter().flatten().flatten() {
        // lenivo: uvoľní sa hneď, ako ho nikto nepoužíva (prehrávač, ktorý ešte dobieha)
        let _ = sys::odpoj_s(&b.path().to_string_lossy(), true);
        let _ = std::fs::remove_dir(b.path());
    }
    let _ = std::fs::remove_dir_all(beh);
}

/// Pripojí oddiel `/dev/<oddiel>` len na čítanie do `bod`. `Err(true)` = zariadenie je zaneprázdnené (pripojené
/// inde s inými voľbami), `Err(false)` = žiadny známy súborový systém.
fn pripoj(oddiel: &str, bod: &Path) -> Result<(), bool> {
    // mená súborov v UTF-8 (H250); ext4 s `noload` – denník sa neprehrá, na cudzí disk sa nezapíše nič (H327)
    let typy = [
        ("vfat", "utf8"),
        ("exfat", "iocharset=utf8"),
        ("ntfs3", "iocharset=utf8"),
        ("ext4", super::super::VOLBY_EXT4_CITANIE),
    ];
    let priznaky = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
    let (zariadenie, bod) = (format!("/dev/{oddiel}"), bod.to_string_lossy());
    let mut zaneprazdnene = false;
    for (typ, volby) in typy {
        match sys::pripoj_s_volbami(&zariadenie, &bod, typ, priznaky, volby) {
            Ok(()) => return Ok(()),
            // EBUSY
            Err(e) if e.raw_os_error() == Some(16) => zaneprazdnene = true,
            Err(_) => {}
        }
    }
    Err(zaneprazdnene)
}

struct Vlakno {
    s: Arc<Spolocne>,
    tx: mpsc::Sender<Vysledok>,
    jazyk: Jazyk,
    koren: PathBuf,
    /// karta ORCHIDEA (nosič systému)
    karta: Option<OddielKarty>,
    /// dátový oddiel pripojený medzi rýchlymi náhľadmi idúcimi po sebe
    otvorena: Option<Otvorene>,
    /// body pripojenia zariadení tohto behu
    body: Vec<PathBuf>,
    /// posledná kópia skladby v pamäti (vždy najviac jedna)
    kopia: Option<PathBuf>,
    kopii: u32,
    teplo: crate::plagaty::Teplo,
    posledny_ostry: Option<Instant>,
}

impl Vlakno {
    fn nove(
        s: Arc<Spolocne>,
        tx: mpsc::Sender<Vysledok>,
        jazyk: Jazyk,
        koren: PathBuf,
        karta: Option<OddielKarty>,
        teplo: crate::plagaty::Teplo,
    ) -> Vlakno {
        Vlakno {
            s,
            tx,
            jazyk,
            koren,
            karta,
            otvorena: None,
            body: Vec::new(),
            kopia: None,
            kopii: 0,
            teplo,
            posledny_ostry: None,
        }
    }

    /// Ďalšia úloha (čaká na ňu); `None` = koniec.
    fn dalsia(&mut self) -> Option<Uloha> {
        let s = Arc::clone(&self.s);
        let mut f = s.fronta.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if f.koniec {
                return None;
            }
            // ako dlho spať: `None` = úloha je na rade hneď, `Some(None)` = kým nepríde úloha, `Some(Some(d))` = čas
            let (na_rade, spat) = match f.na_rade() {
                None => (None, Some(None)),
                Some(i) if f.ulohy[i].je_ostry_nahlad() => {
                    let od_ostreho = self.posledny_ostry.map_or(Duration::MAX, |t| t.elapsed());
                    let teplota = (self.teplo.citaj)();
                    let d = cakanie_ostreho(f.cinnost.elapsed(), od_ostreho, teplota, self.teplo.ciel);
                    (Some(i), d.map(Some))
                }
                Some(i) => (Some(i), None),
            };
            let Some(spat) = spat else {
                f.pracuje = true;
                return f.ulohy.remove(na_rade?);
            };
            // nič na práci: karta sa pustí (iné vlákna na ňu čakajú) – mimo zámku fronty, odpojenie môže trvať a
            // slučka obrazovky na frontu nesmie čakať; potom sa fronta pozrie znova
            f.pracuje = false;
            if self.otvorena.is_some() {
                drop(f);
                self.otvorena = None;
                f = s.fronta.lock().unwrap_or_else(|e| e.into_inner());
                continue;
            }
            f = match spat {
                None => s.zmena.wait(f).unwrap_or_else(|e| e.into_inner()),
                Some(d) => s.zmena.wait_timeout(f, d).unwrap_or_else(|e| e.into_inner()).0,
            };
        }
    }

    fn bez(mut self) {
        while let Some(u) = self.dalsia() {
            // karta ostáva pripojená len pre ďalšie čítanie z krabičky – iná práca (prehľad disku) ju nesmie držať
            if !u.z_krabicky() {
                self.otvorena = None;
            }
            let drzi = u.drzi_kartu();
            self.vykonaj(u);
            if !drzi {
                self.otvorena = None;
            }
        }
        // upratanie: karta, zariadenia, dočasné súbory
        self.otvorena = None;
        uprac_beh(&self.koren);
        if !self.body.is_empty() {
            println!("TV LÝRA: zariadenia odpojené ({})", self.body.len());
        }
    }

    fn posli(&self, v: Vysledok) {
        let _ = self.tx.send(v);
    }

    /// Koreň dátového oddielu nosiča systému (pripojí ho, ak ešte nie je).
    fn koren_krabicky(&mut self) -> Option<PathBuf> {
        if self.otvorena.is_none() {
            let k = self.karta.as_ref().filter(|k| k.ma_datovy())?;
            self.otvorena = k.otvor_na_datovom_citanie("").ok();
        }
        self.otvorena.as_ref().map(|o| o.priecinok().to_path_buf())
    }

    fn cesta(&mut self, odkial: &Odkial) -> Option<PathBuf> {
        match odkial {
            Odkial::Cesta(p) => Some(p.clone()),
            Odkial::Krabicka(rel) => Some(self.koren_krabicky()?.join(rel)),
        }
    }

    /// Súbor (celý, alebo len prvých `zaciatok` bajtov); `Err(true)` = väčší ako `najviac`.
    fn citaj(&mut self, odkial: &Odkial, najviac: u64, zaciatok: Option<usize>) -> Result<Vec<u8>, bool> {
        use std::io::Read;
        let cesta = self.cesta(odkial).ok_or(false)?;
        let f = std::fs::File::open(cesta).map_err(|_| false)?;
        match zaciatok {
            Some(n) => {
                let mut v = Vec::with_capacity(n);
                f.take(n as u64).read_to_end(&mut v).map_err(|_| false)?;
                Ok(v)
            }
            None => {
                let dlzka = f.metadata().map_err(|_| false)?.len();
                if dlzka > najviac {
                    return Err(true);
                }
                let mut v = Vec::with_capacity(dlzka as usize);
                f.take(najviac + 1).read_to_end(&mut v).map_err(|_| false)?;
                if v.len() as u64 > najviac { Err(true) } else { Ok(v) }
            }
        }
    }

    fn vykonaj(&mut self, u: Uloha) {
        match u {
            Uloha::PrehladZariadenia { miesto, oddiel } => {
                let t = Instant::now();
                let bod = self.koren.join("zariadenia").join(&oddiel);
                let pripojene = std::fs::create_dir_all(&bod).is_ok() && pripoj(&oddiel, &bod).is_ok();
                let (index, bod) = if pripojene {
                    self.body.push(bod.clone());
                    let ix = prehladaj(&bod, &CastPrehladu::cele(), &self.s.prerusit);
                    (Some(Arc::new(ix)), Some(bod))
                } else {
                    let _ = std::fs::remove_dir(&bod);
                    (None, None)
                };
                self.posli(Vysledok::Prehlad { miesto, index, bod, ms: t.elapsed().as_millis() as u64 });
            }
            Uloha::PrehladKrabicky { miesto } => {
                let t = Instant::now();
                let index = self
                    .koren_krabicky()
                    .map(|koren| Arc::new(prehladaj(&koren, &casti_kniznice(self.jazyk), &self.s.prerusit)));
                self.posli(Vysledok::Prehlad {
                    miesto,
                    index,
                    bod: None,
                    ms: t.elapsed().as_millis() as u64,
                });
            }
            Uloha::Fotka { miesto, id, odkial, rozmer } => {
                let obraz = match self.citaj(&odkial, obrazky::NAJVIAC_SUBOR_FOTKY, None) {
                    Ok(d) => obrazky::fotka_na_obrazovku(&d, rozmer.0, rozmer.1),
                    Err(true) => Err(ChybaFotky::Privelka),
                    Err(false) => Err(ChybaFotky::Nezobrazitelna),
                };
                self.posli(Vysledok::Fotka { miesto, id, obraz });
            }
            Uloha::Nahlad { miesto, id, odkial, rozmer: _, ostry: false } => {
                let obraz = self
                    .citaj(&odkial, u64::MAX, Some(obrazky::HLAVICKA_NAHLADU))
                    .ok()
                    .and_then(|d| obrazky::rychly_nahlad(&d));
                self.posli(Vysledok::Nahlad { miesto, id, obraz, ostry: false });
            }
            Uloha::Nahlad { miesto, id, odkial, rozmer, ostry: true } => {
                let obraz = self
                    .citaj(&odkial, obrazky::NAJVIAC_SUBOR_FOTKY, None)
                    .ok()
                    .and_then(|d| obrazky::ostry_nahlad(&d, rozmer.0, rozmer.1).ok());
                self.posledny_ostry = Some(Instant::now());
                self.posli(Vysledok::Nahlad { miesto, id, obraz, ostry: true });
            }
            Uloha::Kopia { miesto, id, cesta, najviac } => {
                let subor = self.skopiruj(&cesta, najviac);
                self.posli(Vysledok::Kopia { miesto, id, subor });
            }
            Uloha::Odpoj { bod } => {
                if let Some(i) = self.body.iter().position(|b| *b == bod) {
                    self.body.swap_remove(i);
                    let _ = sys::odpoj_s(&bod.to_string_lossy(), true);
                    let _ = std::fs::remove_dir(&bod);
                }
            }
        }
    }

    /// Skladba z krabičky do pamäte (predošlá kópia sa zmaže – vždy najviac jedna).
    fn skopiruj(&mut self, cesta: &Path, najviac: u64) -> Result<PathBuf, ChybaKopie> {
        if let Some(stara) = self.kopia.take() {
            let _ = std::fs::remove_file(stara);
        }
        let data = self
            .citaj(&Odkial::Krabicka(cesta.to_path_buf()), najviac, None)
            .map_err(|velka| if velka { ChybaKopie::Privelka } else { ChybaKopie::Necitatelna })?;
        let priecinok = self.koren.join("hudba");
        std::fs::create_dir_all(&priecinok).map_err(|_| ChybaKopie::Necitatelna)?;
        // prípona ostáva (prehrávač podľa nej nič nerozhoduje, ale denník zdroja ju uvádza); meno súboru nie
        let pripona = cesta
            .extension()
            .and_then(|p| p.to_str())
            .filter(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
            .unwrap_or("bin")
            .to_ascii_lowercase();
        self.kopii += 1;
        let ciel = priecinok.join(format!("skladba-{}.{pripona}", self.kopii));
        std::fs::write(&ciel, data).map_err(|_| ChybaKopie::Necitatelna)?;
        self.kopia = Some(ciel.clone());
        Ok(ciel)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h424_poradie_uloh() {
        let cesta = || Odkial::Cesta(PathBuf::from("/x"));
        let mut f = Fronta { ulohy: VecDeque::new(), koniec: false, pracuje: false, cinnost: Instant::now() };
        assert_eq!(f.na_rade(), None);
        f.ulohy.push_back(Uloha::Nahlad { miesto: 1, id: 1, odkial: cesta(), rozmer: (1, 1), ostry: true });
        f.ulohy.push_back(Uloha::Nahlad { miesto: 1, id: 2, odkial: cesta(), rozmer: (1, 1), ostry: false });
        f.ulohy.push_back(Uloha::Nahlad { miesto: 1, id: 3, odkial: cesta(), rozmer: (1, 1), ostry: false });
        f.ulohy.push_back(Uloha::PrehladKrabicky { miesto: 2 });
        f.ulohy.push_back(Uloha::Fotka { miesto: 1, id: 4, odkial: cesta(), rozmer: (1, 1) });
        // fotka na celú obrazovku, prehľad, rýchle náhľady v poradí príchodu, ostrý posledný
        let mut poradie = Vec::new();
        while let Some(i) = f.na_rade() {
            poradie.push(match f.ulohy.remove(i).unwrap() {
                Uloha::Fotka { id, .. } => format!("fotka{id}"),
                Uloha::PrehladKrabicky { .. } => "prehlad".into(),
                Uloha::Nahlad { id, ostry, .. } => format!("{}{id}", if ostry { "ostry" } else { "rychly" }),
                _ => "?".into(),
            });
        }
        assert_eq!(poradie, ["fotka4", "prehlad", "rychly2", "rychly3", "ostry1"]);
        // karta ostáva pripojená len medzi rýchlymi náhľadmi z krabičky
        let z_krabicky = |ostry| Uloha::Nahlad {
            miesto: 1,
            id: 1,
            odkial: Odkial::Krabicka(PathBuf::from("ORCHIDEA/ALBUM/a.jpg")),
            rozmer: (1, 1),
            ostry,
        };
        assert!(z_krabicky(false).drzi_kartu() && !z_krabicky(true).drzi_kartu());
        assert!(z_krabicky(false).z_krabicky() && z_krabicky(true).z_krabicky());
        let zo_zariadenia = Uloha::Nahlad { miesto: 1, id: 1, odkial: cesta(), rozmer: (1, 1), ostry: false };
        assert!(!zo_zariadenia.drzi_kartu() && !zo_zariadenia.z_krabicky());
        assert!(Uloha::PrehladKrabicky { miesto: 1 }.z_krabicky());
        assert!(!Uloha::PrehladZariadenia { miesto: 1, oddiel: "sdb1".into() }.z_krabicky());
    }

    /// Ostrý náhľad čaká na pokoj po klávese a na teplotu (cieľ tepelného strážcu).
    #[test]
    fn h424_ostry_nahlad_caka_na_pokoj_a_chlad() {
        let ms = Duration::from_millis;
        let dlho = Duration::from_secs(60);
        // hneď po klávese: do konca pokoja
        assert_eq!(cakanie_ostreho(ms(0), dlho, Some(40.0), 60.0), Some(POKOJ_PRED_OSTRYM));
        assert_eq!(cakanie_ostreho(ms(300), dlho, Some(40.0), 60.0), Some(ms(100)));
        // pokoj a chlad: hneď, aj jeden za druhým
        assert_eq!(cakanie_ostreho(ms(400), ms(0), Some(59.9), 60.0), None);
        // bez merania teploty bez obmedzenia
        assert_eq!(cakanie_ostreho(dlho, ms(0), None, 60.0), None);
        // v teple (cieľ až cieľ + 10 °C): jeden za rozostup
        assert_eq!(cakanie_ostreho(dlho, ms(0), Some(60.0), 60.0), Some(ROZOSTUP_V_TEPLE));
        assert_eq!(cakanie_ostreho(dlho, ms(1000), Some(69.9), 60.0), Some(ms(500)));
        assert_eq!(cakanie_ostreho(dlho, ROZOSTUP_V_TEPLE, Some(65.0), 60.0), None);
        // horúca krabička: stoja, kým nevychladne
        assert_eq!(cakanie_ostreho(dlho, dlho, Some(70.0), 60.0), Some(KONTROLA_HORUCAVY));
        assert_eq!(cakanie_ostreho(dlho, dlho, Some(85.0), 60.0), Some(KONTROLA_HORUCAVY));
    }

    /// Upratanie po predošlom procese: priečinky cudzieho pid sa zmažú, priečinky tohto procesu ostanú.
    #[test]
    fn h424_upratanie_starych_behov() {
        let d = std::env::temp_dir().join(format!("lyra-praca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("111-0/zariadenia/sdb1")).unwrap();
        std::fs::create_dir_all(d.join("111-0/hudba")).unwrap();
        std::fs::write(d.join("111-0/hudba/skladba-1.mp3"), b"x").unwrap();
        std::fs::create_dir_all(d.join("222-3/hudba")).unwrap();
        uprac_stare(&d, 222);
        assert!(!d.join("111-0").exists(), "starý beh preč");
        assert!(d.join("222-3/hudba").is_dir(), "beh tohto procesu ostáva");
        // koreň, ktorý nie je, nie je chyba
        uprac_stare(&d.join("nie-je"), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Vlákno práce bez krabičky (počítač): fotka a náhľady zo súboru, chyby namiesto ticha, koniec uprace.
    #[test]
    fn h424_vlakno_prace_fotky_zo_suboru() {
        let d = std::env::temp_dir().join(format!("lyra-praca-fotky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // malý JPEG vlastným kodérom
        let o = orchidea_formaty::Obraz::novy(
            64,
            48,
            orchidea_formaty::Model::Rgb,
            false,
            orchidea_formaty::Vzorky::U8(vec![120; 64 * 48 * 3]),
        )
        .unwrap();
        let jpeg = orchidea_formaty::zapis(&o, orchidea_formaty::Format::Jpeg).unwrap();
        std::fs::write(d.join("a.jpg"), &jpeg).unwrap();
        std::fs::write(d.join("zla.jpg"), b"nie je fotka").unwrap();
        let p = Praca::spusti_s(Jazyk::Sk, None, crate::plagaty::Teplo::ziadne()).unwrap();
        let cesta = |m: &str| Odkial::Cesta(d.join(m));
        p.pridaj(Uloha::Nahlad { miesto: 1, id: 1, odkial: cesta("a.jpg"), rozmer: (32, 24), ostry: false });
        p.pridaj(Uloha::Nahlad { miesto: 1, id: 2, odkial: cesta("a.jpg"), rozmer: (32, 24), ostry: true });
        p.pridaj(Uloha::Fotka { miesto: 1, id: 3, odkial: cesta("a.jpg"), rozmer: (1920, 1080) });
        p.pridaj(Uloha::Fotka { miesto: 1, id: 4, odkial: cesta("zla.jpg"), rozmer: (1920, 1080) });
        p.pridaj(Uloha::Fotka { miesto: 1, id: 5, odkial: cesta("nie-je.jpg"), rozmer: (1920, 1080) });
        let mut vysledky = Vec::new();
        while vysledky.len() < 5 {
            vysledky.push(p.vysledky.recv_timeout(Duration::from_secs(30)).expect("výsledok"));
        }
        let mut videne = [false; 5];
        for v in vysledky {
            match v {
                // bez Exif rýchly náhľad nie je
                Vysledok::Nahlad { id: 1, obraz, ostry: false, .. } => {
                    assert!(obraz.is_none());
                    videne[0] = true;
                }
                Vysledok::Nahlad { id: 2, obraz, ostry: true, .. } => {
                    let o = obraz.expect("ostrý náhľad");
                    assert_eq!((o.w, o.h), (32, 24));
                    videne[1] = true;
                }
                Vysledok::Fotka { id: 3, obraz, .. } => {
                    let o = obraz.expect("fotka");
                    assert_eq!((o.w, o.h), (64, 48));
                    videne[2] = true;
                }
                Vysledok::Fotka { id: 4, obraz, .. } => {
                    assert_eq!(obraz, Err(ChybaFotky::Nezobrazitelna));
                    videne[3] = true;
                }
                Vysledok::Fotka { id: 5, obraz, .. } => {
                    assert_eq!(obraz, Err(ChybaFotky::Nezobrazitelna));
                    videne[4] = true;
                }
                x => panic!("nečakaný výsledok {x:?}"),
            }
        }
        assert_eq!(videne, [true; 5]);
        // po poslednej úlohe vlákno zaspí (príznak práce zhasne hneď, ako sa vráti k fronte)
        let od = Instant::now();
        while (p.pracuje() || p.caka()) && od.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!p.pracuje() && !p.caka());
        drop(p);
        let _ = std::fs::remove_dir_all(&d);
    }
}
