//! **Vlákno knižnice:** zistí, čo sa v priečinkoch zmenilo, prečíta len to a zostaví novú knižnicu. Beží s nízkou
//! prednosťou a pri čakaní na prácu nerobí nič.

use super::index::{self, Koren, PAMATAT_S, Zaznam};
use super::kniznica::Kniznica;
use super::priecinky::{Najdeny, Obsah, prejdi};
use super::{StavPriecinka, Zdielane, citanie, zamok};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Ako často sa počas čítania ohlási priebeh a ukladá, čo je hotové.
const OHLAS: Duration = Duration::from_millis(500);
const UKLADAJ: Duration = Duration::from_secs(60);
/// Priebežná knižnica sa prvý raz ukáže po tomto čase, potom tak, aby jej skladanie zabralo najviac pätinu času.
const UKAZ: Duration = Duration::from_secs(1);

pub enum Povel {
    /// Vybrané priečinky; číslo je kolo, v ktorom povel platí.
    Priecinky(Vec<PathBuf>, u64),
    Skontroluj(u64),
}

/// Súbor, ktorý treba prečítať.
struct NaCitanie {
    koren: usize,
    /// miesto starého záznamu; nový sa pridá na koniec
    stary: Option<usize>,
    id: u64,
    pridane: i64,
    subor: Najdeny,
}

pub struct Vlakno {
    pamat: PathBuf,
    spolocne: Zdielane,
    kolo: Arc<AtomicU64>,
    zobud: Arc<dyn Fn() + Send + Sync>,
    korene: Vec<Koren>,
    /// záznamy z priečinkov, ktoré človek odobral; ak ich nahradil nadradeným, skladby si nechajú čísla
    odobrate: Vec<Arc<Zaznam>>,
}

/// Prednosť vlákna: procesor aj disk najprv všetko ostatné.
#[cfg(windows)]
fn nizka_prednost() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(vlakno: *mut std::ffi::c_void, prednost: i32) -> i32;
    }
    /// THREAD_MODE_BACKGROUND_BEGIN (winbase.h): nízka prednosť procesora, disku aj pamäte
    const NA_POZADI: i32 = 0x0001_0000;
    // SAFETY: GetCurrentThread vracia stálu zástupnú hodnotu vlastného vlákna, SetThreadPriority nič nezapisuje do
    // našej pamäte; neúspech nevadí, vlákno pôjde s bežnou prednosťou
    unsafe {
        SetThreadPriority(GetCurrentThread(), NA_POZADI);
    }
}

#[cfg(not(windows))]
fn nizka_prednost() {}

impl Vlakno {
    pub fn nove(
        pamat: &Path,
        spolocne: Zdielane,
        kolo: Arc<AtomicU64>,
        zobud: Arc<dyn Fn() + Send + Sync>,
    ) -> Vlakno {
        Vlakno { pamat: pamat.to_path_buf(), spolocne, kolo, zobud, korene: Vec::new(), odobrate: Vec::new() }
    }

    pub fn bez(mut self, prijmi: &Receiver<Povel>) {
        nizka_prednost();
        self.korene = index::nacitaj(&self.pamat);
        while let Ok(p) = prijmi.recv() {
            let kolo = match p {
                Povel::Priecinky(v, kolo) => {
                    self.nastav(v);
                    kolo
                }
                Povel::Skontroluj(kolo) => kolo,
            };
            if self.plati(kolo) {
                self.skontroluj(kolo);
            }
        }
    }

    fn plati(&self, kolo: u64) -> bool {
        self.kolo.load(Ordering::SeqCst) == kolo
    }

    fn nastav(&mut self, cesty: Vec<PathBuf>) {
        let mut stare = std::mem::take(&mut self.korene);
        self.korene = cesty
            .into_iter()
            .map(|c| match stare.iter().position(|k| k.cesta == c) {
                Some(i) => stare.swap_remove(i),
                None => Koren::novy(c),
            })
            .collect();
        self.odobrate = stare.into_iter().flat_map(|k| k.zaznamy).collect();
        // čo je uložené, ukáže sa hneď, ešte pred prehľadaním
        for k in &mut self.korene {
            k.nedostupny = !k.cesta.is_dir();
        }
        self.ukaz();
    }

    /// Zostaví knižnicu a vymení ju za predošlú; vráti, ako dlho to trvalo.
    fn ukaz(&self) -> Duration {
        let zaciatok = Instant::now();
        let nova = Arc::new(Kniznica::zostav(&self.korene));
        let trvalo = zaciatok.elapsed();
        let predosla = {
            let mut s = zamok(&self.spolocne);
            s.verzia += 1;
            s.zmena = true;
            self.dopln_stav(&mut s.stav);
            std::mem::replace(&mut s.kniznica, nova)
        };
        // uvoľnenie starej knižnice nesmie zdržať toho, kto čaká na zámok
        drop(predosla);
        (self.zobud)();
        trvalo
    }

    fn dopln_stav(&self, s: &mut super::StavCitania) {
        let necitatelne = |z: &&Arc<Zaznam>| z.udaje.is_none() && z.chyba_od.is_none() && z.cas != 0;
        let dostupne = self.korene.iter().filter(|k| !k.nedostupny);
        s.preskocenych = dostupne.flat_map(|k| &k.zaznamy).filter(necitatelne).count();
        let cita = s.cita;
        let stav = |k: &Koren| StavPriecinka { cita: cita && !k.nedostupny, nedostupny: k.nedostupny };
        s.priecinky = self.korene.iter().map(stav).collect();
    }

    fn ohlas(&self, cita: bool, hotovo: usize, celkom: Option<usize>) {
        {
            let mut s = zamok(&self.spolocne);
            (s.stav.cita, s.stav.hotovo, s.stav.celkom) = (cita, hotovo, celkom);
            for (p, k) in s.stav.priecinky.iter_mut().zip(&self.korene) {
                (p.cita, p.nedostupny) = (cita && !k.nedostupny, k.nedostupny);
            }
            s.zmena = true;
        }
        (self.zobud)();
    }

    fn uloz(&self) {
        // bez miesta na disku sa nabudúce číta znova; človeku to netreba hlásiť
        let _ = index::uloz(&self.pamat, &self.korene);
    }

    /// Porovná priečinky so zapamätaným stavom a prečíta, čo pribudlo alebo sa zmenilo.
    fn skontroluj(&mut self, kolo: u64) {
        if self.korene.iter().all(|k| k.zaznamy.is_empty()) {
            self.ohlas(true, 0, None);
        }
        let teraz = crate::system::teraz();
        let (caka, zmena) = self.porovnaj(kolo, teraz);
        if !self.plati(kolo) {
            return;
        }
        self.odobrate = Vec::new();
        if caka.is_empty() {
            if zmena {
                self.uloz();
                self.ukaz();
            }
            self.ohlas(false, 0, None);
            return;
        }
        let celkom = caka.len();
        self.ohlas(true, 0, Some(celkom));
        if zmena {
            self.ukaz();
        }
        let (mut ohlasene, mut ulozene) = (Instant::now(), Instant::now());
        let (mut ukazane, mut odstup) = (Instant::now(), UKAZ);
        for (i, n) in caka.into_iter().enumerate() {
            if !self.plati(kolo) {
                break;
            }
            let k = &mut self.korene[n.koren];
            let udaje = citanie::precitaj(&k.cesta, &n.subor.cesta, n.subor.velkost);
            let z = Arc::new(Zaznam {
                id: n.id,
                cesta: n.subor.cesta,
                velkost: n.subor.velkost,
                cas: n.subor.cas,
                pridane: n.pridane,
                chyba_od: None,
                udaje,
            });
            match n.stary {
                Some(i) => k.zaznamy[i] = z,
                None => k.zaznamy.push(z),
            }
            if ohlasene.elapsed() >= OHLAS {
                self.ohlas(true, i + 1, Some(celkom));
                ohlasene = Instant::now();
            }
            if ukazane.elapsed() >= odstup {
                odstup = UKAZ.max(self.ukaz() * 5);
                ukazane = Instant::now();
            }
            if ulozene.elapsed() >= UKLADAJ {
                self.uloz();
                ulozene = Instant::now();
            }
        }
        self.uloz();
        if self.plati(kolo) {
            // koniec sa ohlási, až keď je hotová aj knižnica
            self.ukaz();
            self.ohlas(false, celkom, Some(celkom));
        }
    }

    /// Vráti, čo treba prečítať, a či sa inak zmenilo niečo, čo je vidieť.
    fn porovnaj(&mut self, kolo: u64, teraz: i64) -> (Vec<NaCitanie>, bool) {
        let obsahy: Vec<Option<Obsah>> =
            self.korene.iter().map(|k| prejdi(&k.cesta, &|| self.plati(kolo))).collect();
        if !self.plati(kolo) {
            return (Vec::new(), false);
        }
        let mut zmena = false;
        let mut pribudli: Vec<(usize, Najdeny)> = Vec::new();
        let mut caka: Vec<NaCitanie> = Vec::new();
        for (i, (k, obsah)) in self.korene.iter_mut().zip(obsahy).enumerate() {
            let Some(o) = obsah else {
                zmena |= !std::mem::replace(&mut k.nedostupny, true);
                continue;
            };
            zmena |= std::mem::replace(&mut k.nedostupny, false);
            if k.obrazky != o.obrazky {
                (k.obrazky, zmena) = (o.obrazky, true);
            }
            let mut nove: HashMap<String, Najdeny> =
                o.hudba.into_iter().map(|n| (n.cesta.clone(), n)).collect();
            let mut ostane = Vec::with_capacity(k.zaznamy.len());
            for z in std::mem::take(&mut k.zaznamy) {
                let Some(n) = nove.remove(&z.cesta) else {
                    // súbor v priečinku nie je; pamätá sa, kým sa nevráti alebo kým čas neuplynie
                    let od = z.chyba_od.unwrap_or(teraz);
                    zmena |= z.chyba_od.is_none();
                    if teraz - od < PAMATAT_S {
                        ostane.push(Arc::new(Zaznam { chyba_od: Some(od), ..(*z).clone() }));
                    }
                    continue;
                };
                if n.v_cloude || n.velkost == z.velkost && n.cas == z.cas {
                    zmena |= z.chyba_od.is_some();
                    ostane.push(match z.chyba_od {
                        Some(_) => Arc::new(Zaznam { chyba_od: None, ..(*z).clone() }),
                        None => z,
                    });
                } else {
                    let stary = Some(ostane.len());
                    caka.push(NaCitanie { koren: i, stary, id: z.id, pridane: z.pridane, subor: n });
                    // kým sa neprečíta znova, platia staré údaje; bez času sa po prerušení prečíta nabudúce
                    ostane.push(Arc::new(Zaznam { cas: 0, chyba_od: None, ..(*z).clone() }));
                }
            }
            k.zaznamy = ostane;
            let mut nove: Vec<_> = nove.into_values().collect();
            nove.sort_by(|a, b| a.cesta.cmp(&b.cesta));
            pribudli.extend(nove.into_iter().map(|n| (i, n)));
        }
        self.zarad_nove(pribudli, teraz, &mut caka, &mut zmena);
        (caka, zmena)
    }

    /// Novým súborom dá čísla. Presunutý súbor (rovnaká veľkosť a čas ako ten, čo zmizol) dostane staré aj s údajmi.
    fn zarad_nove(
        &mut self,
        pribudli: Vec<(usize, Najdeny)>,
        teraz: i64,
        caka: &mut Vec<NaCitanie>,
        zmena: &mut bool,
    ) {
        if pribudli.is_empty() {
            return;
        }
        let vsetky = || self.korene.iter().flat_map(|k| &k.zaznamy);
        let mut cisla: HashSet<u64> = vsetky().chain(&self.odobrate).map(|z| z.id).collect();
        let mut stratene: HashMap<(u64, i64), Vec<Arc<Zaznam>>> = HashMap::new();
        for z in vsetky().filter(|z| z.chyba_od.is_some()).chain(&self.odobrate) {
            stratene.entry((z.velkost, z.cas)).or_default().push(z.clone());
        }
        let meno = |c: &str| c.rsplit('/').next().unwrap_or_default().to_string();
        let mut presunute = HashSet::new();
        for (koren, n) in pribudli {
            if let Some(v) = stratene.get_mut(&(n.velkost, n.cas)).filter(|v| !v.is_empty()) {
                // pri viacerých rovnakých rozhodne meno súboru
                let i = v.iter().position(|z| meno(&z.cesta) == meno(&n.cesta)).unwrap_or(0);
                let z = v.swap_remove(i);
                presunute.insert(z.id);
                self.korene[koren].zaznamy.push(Arc::new(Zaznam {
                    cesta: n.cesta,
                    chyba_od: None,
                    ..(*z).clone()
                }));
                *zmena = true;
                continue;
            }
            let cele = format!("{}\n{}", self.korene[koren].cesta.display(), n.cesta);
            let mut id = lyra_stiahnutie::plan::fnv1a(cele.as_bytes());
            while !cisla.insert(id) {
                id = id.wrapping_add(1);
            }
            let pridane = n.vznikol.unwrap_or(n.cas / 1000).clamp(0, teraz.max(0));
            if n.v_cloude {
                // čítaním by sa začal sťahovať z cloudu; pri ďalšej kontrole sa pozrie, či už je v počítači
                self.korene[koren].zaznamy.push(Arc::new(Zaznam {
                    id,
                    cesta: n.cesta,
                    velkost: n.velkost,
                    cas: 0,
                    pridane,
                    chyba_od: None,
                    udaje: None,
                }));
                continue;
            }
            caka.push(NaCitanie { koren, stary: None, id, pridane, subor: n });
        }
        if !presunute.is_empty() {
            for k in &mut self.korene {
                k.zaznamy.retain(|z| z.chyba_od.is_none() || !presunute.contains(&z.id));
            }
        }
    }
}
