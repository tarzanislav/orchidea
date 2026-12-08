//! **H106 – samostatný zvuk živého HLS vo vlastnom vlákne** „lyra-zvuk“ (`EXT-X-MEDIA:TYPE=AUDIO` s `URI`,
//! RFC 8216 §4.3.4.1).
//!
//! Do H104 sa zvukové vydanie sťahovalo v tom istom vlákne „lyra-prud“ ako obraz: keď server zvuku prijal spojenie
//! a nič neposlal (TCP visí), jeden pokus držal vlákno až do času spojenia 10 s alebo nečinnosti 20 s – **obraz
//! stál s ním**. Teraz:
//!
//! - **Vlákno zvuku** otvorí zvukový zoznam a prvý segment (stopy), potom číta pakety do **ohraničenej fronty**
//!   ([`crate::VolbyHls::fronta_zvuku`] bajtov, najviac [`NAJVIAC_PAKETOV`]); plná fronta = vlákno spí, kým
//!   neklesne pod 3/4. Obnova po chybe (opakovanie s odstupom, skok na živý okraj) beží vo vlákne zvuku ako
//!   doteraz – vlákno spí na budík kontajnera (`vlakno::budik`), nie po 20 ms.
//! - **Spájanie podľa času** ostáva v kontajneri obrazu (`hls`): berie pakety z fronty bez čakania. Paket nesie aj
//!   číslo segmentu (H80 – nájdenie segmentu pri zmene jazyka).
//! - **Zastavenie** (Stop, prepnutie stanice, zmena jazyka, zahodenie): príznak + zobudenie. Vlákno potom už
//!   nepošle žiadnu požiadavku (opakovania klienta a obnova sa pýtajú `vlakno::zastavene`). Ak práve visí
//!   v čítaní zo siete, skončí, keď čítanie vyprší (nečinnosť spojenia) – nikto naň nečaká. Vlákno „lyra-prud“,
//!   z ktorého vzniklo, ho zastaví hneď pri svojom Stop (`vlakno::Rodic`).
//! - **Budenie** vlákna „lyra-prud“: len keď na zvuk čaká (prázdna fronta) a zvuk prišiel, alebo po otvorení.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::{Paket, Stopa};

use crate::hls::KontajnerHls;
use crate::vlakno::{self, Rodic, Zastavitelne};

/// Najviac paketov vo fronte zvuku (ochrana pri veľmi malých paketoch).
pub const NAJVIAC_PAKETOV: usize = 8192;
/// Čakanie bez budíka kontajnera (nemalo by nastať – živý zoznam vždy ohlási čas ďalšieho načítania).
const CAKANIE_BEZ_BUDIKA: Duration = Duration::from_millis(20);

/// Otvorené zvukové vydanie: stopy a číslo prvého segmentu (Media Sequence Number).
#[derive(Debug, Clone)]
pub(crate) struct OtvorenyZvuk {
    pub stopy: Vec<Stopa>,
    pub prvy: u64,
}

#[derive(Default)]
struct StavZvuku {
    otvorene: Option<Vysledok<OtvorenyZvuk>>,
    /// paket a číslo jeho segmentu
    fronta: VecDeque<(Paket, Option<u64>)>,
    bajtov: usize,
    nasytene: bool,
    /// zvuk skončil (zoznam s koncom) alebo chybou
    koniec: bool,
    chyba: Option<Chyba>,
    /// obnova po chybe čaká na ďalší pokus (obraz smie ísť sám)
    v_obnove: bool,
    /// (číslo, trvanie ns) segmentov aktuálneho zoznamu – H80 vzdialenosť od konca pri zmene jazyka
    zoznam: Vec<(u64, u64)>,
    /// kontajner čaká na sieť do tohto času (budík)
    caka_do: Option<Instant>,
    caka: bool,
    zastav: bool,
    /// vlákno „lyra-prud“ čaká na zvuk – zobudiť ho, keď príde
    rodic_caka: bool,
    /// rozpočet fronty (B)
    najviac: usize,
}

impl StavZvuku {
    fn naplnena(&self) -> bool {
        self.bajtov >= self.najviac || self.fronta.len() >= NAJVIAC_PAKETOV
    }

    fn pod_tromi_stvrtinami(&self) -> bool {
        self.bajtov < self.najviac / 4 * 3 && self.fronta.len() < NAJVIAC_PAKETOV / 4 * 3
    }
}

struct SpolocneZvuku {
    stav: Mutex<StavZvuku>,
    /// budí vlákno zvuku (miesto vo fronte, zastavenie)
    vlakno: Condvar,
    /// budí čakajúceho na otvorenie
    volajuci: Condvar,
    zastavene: Arc<AtomicBool>,
    rodic: Option<Rodic>,
}

impl SpolocneZvuku {
    fn zamkni(&self) -> MutexGuard<'_, StavZvuku> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn zobud_rodica(&self) {
        if let Some(r) = &self.rodic {
            r.zobud();
        }
    }
}

impl Zastavitelne for SpolocneZvuku {
    fn zastav(&self) {
        self.zamkni().zastav = true;
        self.zastavene.store(true, Ordering::Release);
        self.vlakno.notify_all();
        self.volajuci.notify_all();
    }
}

/// Zvukové vydanie, ktoré sa sťahuje vo vlastnom vlákne. Zahodenie vlákno zastaví (nečaká naň).
pub(crate) struct ZvukVoVlakne {
    sp: Arc<SpolocneZvuku>,
    /// adresa zvukového zoznamu (s podpisom – nikdy do výpisu); na posun
    pub adresa: String,
    /// stopy po otvorení
    pub stopy: Vec<Stopa>,
}

impl std::fmt::Debug for ZvukVoVlakne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let st = self.sp.zamkni();
        write!(f, "ZvukVoVlakne({} paketov, {} B, koniec {})", st.fronta.len(), st.bajtov, st.koniec)
    }
}

impl ZvukVoVlakne {
    /// Spustí vlákno: `otvor` otvorí zvukový zoznam (vo vlákne – smie čakať na sieť), potom vlákno plní frontu
    /// najviac `najviac_bajtov`. Spustené z vlákna „lyra-prud“ sa s ním aj zastaví.
    pub(crate) fn spusti<F>(otvor: F, adresa: String, najviac_bajtov: usize) -> Vysledok<ZvukVoVlakne>
    where
        F: FnOnce() -> Vysledok<KontajnerHls> + Send + 'static,
    {
        let rodic = Rodic::tohto_vlakna();
        let sp = Arc::new(SpolocneZvuku {
            stav: Mutex::new(StavZvuku { najviac: najviac_bajtov.max(1), ..StavZvuku::default() }),
            vlakno: Condvar::new(),
            volajuci: Condvar::new(),
            zastavene: Arc::new(AtomicBool::new(false)),
            rodic: rodic.clone(),
        });
        if let Some(r) = &rodic {
            let d: Arc<dyn Zastavitelne> = sp.clone();
            r.pridaj_dieta(Arc::downgrade(&d));
        }
        let s = sp.clone();
        std::thread::Builder::new()
            .name("lyra-zvuk".into())
            .spawn(move || beh(s, otvor))
            .map_err(|e| Chyba::VstupVystup(format!("vlákno lyra-zvuk: {e}")))?;
        Ok(ZvukVoVlakne { sp, adresa, stopy: Vec::new() })
    }

    /// Výsledok otvorenia bez čakania (`None` = ešte sa otvára; zoberie ho – druhé volanie `None`).
    pub(crate) fn otvorene(&mut self) -> Option<Vysledok<OtvorenyZvuk>> {
        let r = self.sp.zamkni().otvorene.take()?;
        if let Ok(o) = &r {
            self.stopy = o.stopy.clone();
        }
        Some(r)
    }

    /// Počká na otvorenie najviac `najdlhsie` (aj kratšie, keď sa vlákno „lyra-prud“ zastaví); `None` = neotvorilo
    /// sa načas.
    pub(crate) fn cakaj_na_otvorenie(&mut self, najdlhsie: Duration) -> Option<Vysledok<OtvorenyZvuk>> {
        let do_kedy = Instant::now() + najdlhsie;
        {
            let mut st = self.sp.zamkni();
            while st.otvorene.is_none() && !st.zastav && !vlakno::zastavene() {
                let zostava = do_kedy.saturating_duration_since(Instant::now());
                if zostava.is_zero() {
                    break;
                }
                // po kúskoch – zastavenie vlákna „lyra-prud“ zastaví aj toto (dieťa) a zobudí čakanie
                st = self.sp.volajuci.wait_timeout(st, zostava).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        self.otvorene()
    }

    /// Ďalší paket zo fronty bez čakania: `Ok(None)` = zatiaľ nič (pozri [`ZvukVoVlakne::skonceny`]).
    pub(crate) fn dalsi(&self) -> Vysledok<Option<(Paket, Option<u64>)>> {
        let mut st = self.sp.zamkni();
        if let Some((p, seg)) = st.fronta.pop_front() {
            st.bajtov = st.bajtov.saturating_sub(p.data.len());
            if st.nasytene && st.pod_tromi_stvrtinami() {
                st.nasytene = false;
                drop(st);
                self.sp.vlakno.notify_all();
            }
            return Ok(Some((p, seg)));
        }
        match st.chyba.take() {
            Some(e) => Err(e),
            None => Ok(None),
        }
    }

    /// Zvuk skončil (fronta prázdna a vlákno dočítalo alebo skončilo chybou).
    pub(crate) fn skonceny(&self) -> bool {
        let st = self.sp.zamkni();
        st.koniec && st.fronta.is_empty() && st.chyba.is_none()
    }

    /// Obnova po chybe čaká na ďalší pokus.
    pub(crate) fn v_obnove(&self) -> bool {
        self.sp.zamkni().v_obnove
    }

    /// (číslo, trvanie ns) segmentov aktuálneho zvukového zoznamu.
    pub(crate) fn zoznam(&self) -> Vec<(u64, u64)> {
        self.sp.zamkni().zoznam.clone()
    }

    /// Vlákno „lyra-prud“ čaká na zvuk – zobudiť ho, keď príde (raz). Ak medzitým prišiel (alebo zvuk skončil),
    /// zobudí ho hneď – inak by spalo do budíka. (Obnovu nie – tú spájanie už vie a čakalo by dokola.)
    pub(crate) fn rodic_caka(&self) {
        let mut st = self.sp.zamkni();
        if !st.fronta.is_empty() || st.koniec {
            st.rodic_caka = false;
            drop(st);
            self.sp.zobud_rodica();
        } else {
            st.rodic_caka = true;
        }
    }

    /// Bajty a pakety vo fronte (skúšky, záznam).
    pub(crate) fn naplnenie(&self) -> (usize, usize) {
        let st = self.sp.zamkni();
        (st.bajtov, st.fronta.len())
    }
}

impl Drop for ZvukVoVlakne {
    fn drop(&mut self) {
        self.sp.zastav();
    }
}

/// Snímka zoznamu pre [`ZvukVoVlakne::zoznam`].
fn snimka_zoznamu(z: &KontajnerHls) -> Vec<(u64, u64)> {
    z.segmenty_zoznamu()
}

/// Telo vlákna zvuku.
fn beh<F>(sp: Arc<SpolocneZvuku>, otvor: F)
where
    F: FnOnce() -> Vysledok<KontajnerHls>,
{
    vlakno::nastav_zastavenie(sp.zastavene.clone());
    let r = otvor();
    let mut z = match r {
        Ok(z) => z,
        Err(e) => {
            {
                // chyba aj pre spájanie (posun = nové vlákno: zvuk skončil chybou → zvuk vo variante, H108 2)
                let mut st = sp.zamkni();
                st.chyba = Some(e.clone());
                st.otvorene = Some(Err(e));
                st.koniec = true;
            }
            sp.volajuci.notify_all();
            sp.zobud_rodica();
            return;
        }
    };
    {
        let mut st = sp.zamkni();
        if st.zastav {
            return;
        }
        st.otvorene = Some(Ok(OtvorenyZvuk { stopy: z.stopy().to_vec(), prvy: z.prvy_segment() }));
        st.zoznam = snimka_zoznamu(&z);
    }
    sp.volajuci.notify_all();
    sp.zobud_rodica();
    loop {
        {
            let mut st = sp.zamkni();
            loop {
                if st.zastav {
                    return;
                }
                if st.nasytene {
                    st = sp.vlakno.wait(st).unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                if st.caka {
                    // živý zoznam bez nových údajov: spí do budíka kontajnera (ďalšie načítanie zoznamu, pokus
                    // obnovy); zastavenie ho zobudí skôr
                    let cakat = st.caka_do.take().map_or(CAKANIE_BEZ_BUDIKA, |t| {
                        t.saturating_duration_since(Instant::now()).min(vlakno::NAJDLHSI_BUDIK)
                    });
                    st.caka = false;
                    if !cakat.is_zero() {
                        st = sp.vlakno.wait_timeout(st, cakat).unwrap_or_else(|e| e.into_inner()).0;
                    }
                    continue;
                }
                break;
            }
        }
        vlakno::vezmi_budik();
        let r = z.dalsi_paket();
        let caka = matches!(r, Ok(None)) && z.caka_na_udaje();
        let budik = vlakno::vezmi_budik();
        let seg = match &r {
            Ok(Some(p)) => z.segment_paketu(p),
            _ => None,
        };
        let v_obnove = z.v_obnove();
        let zoznam = z.zoznam_zmeneny().then(|| snimka_zoznamu(&z));
        let budit = {
            let mut st = sp.zamkni();
            if st.zastav {
                return;
            }
            let pred = (st.fronta.is_empty(), st.v_obnove, st.koniec);
            st.v_obnove = v_obnove;
            if let Some(zoz) = zoznam {
                st.zoznam = zoz;
            }
            let mut skoncit = false;
            match r {
                Ok(Some(p)) => {
                    st.bajtov += p.data.len();
                    st.fronta.push_back((p, seg));
                    if st.naplnena() {
                        st.nasytene = true;
                    }
                }
                Ok(None) if caka => {
                    st.caka = true;
                    st.caka_do = Some(budik.unwrap_or_else(|| Instant::now() + CAKANIE_BEZ_BUDIKA));
                }
                Ok(None) => {
                    st.koniec = true;
                    skoncit = true;
                }
                Err(e) => {
                    st.chyba = Some(e);
                    st.koniec = true;
                    skoncit = true;
                }
            }
            let zmena = pred != (st.fronta.is_empty(), st.v_obnove, st.koniec);
            let budit = st.rodic_caka && zmena;
            if budit {
                st.rodic_caka = false;
            }
            if skoncit {
                drop(st);
                if budit {
                    sp.zobud_rodica();
                }
                return;
            }
            budit
        };
        if budit {
            sp.zobud_rodica();
        }
    }
}
