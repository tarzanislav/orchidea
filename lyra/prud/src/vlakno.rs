//! **Kontajner vo vlákne** – čítačka kontajnera (MKV, MP4, TS … nad zdrojom zo siete) beží vo vlastnom vlákne
//! „lyra-prud“ a plní ohraničenú frontu paketov. Jadro r5 ([`orchidea_media::prehravanie`]) z nej berie bez
//! čakania cez rozhranie [`Kontajner`]: prázdna fronta pred koncom = [`Kontajner::caka_na_udaje`] (jadro to
//! pozná zo živých prúdov D5 – nič nečaká, pokračuje pri ďalšej udalosti). Slučka KLÍČA tak nikdy nečaká na sieť.
//!
//! - **Rozpočet fronty** ([`VolbyVlakna::najviac_bajtov`], [`crate::rozpocet`]): vlákno číta dopredu, kým fronta
//!   nemá rozpočet; potom spí, až kým fronta neklesne pod 3/4 (nečíta po jednom pakete – chladnejšie).
//! - **Posun**: fronta sa hneď vyprázdni, vlákno dostane príkaz s novou generáciou; pakety starej generácie
//!   (prečítané počas posunu) sa zahodia. [`Kontajner::posun`] čaká na skutočný čas posunu najviac
//!   [`VolbyVlakna::cakanie_posunu`] – potom vráti cieľ (skutočný čas ukáže prvý dekódovaný blok).
//! - **Budenie** ([`VolbyVlakna::budic`]): voliteľné volanie, keď do prázdnej fronty prišiel paket, keď je koniec
//!   alebo chyba a keď je hotové otvorenie alebo posun – slučka (napr. `eventfd` KLÍČA) sa zobudí bez dopytovania.
//! - **Zánik**: zahodenie [`KontajnerVoVlakne`] (alebo nedokončeného [`Otvaranie`]) vlákno zastaví – pri
//!   najbližšej príležitosti (čítanie zo siete sa nepreruší, skončí limitom nečinnosti spojenia).
//! - **H80 – prepnutie zvuku za behu** ([`FrontaZvuku`], [`ZasahFronty`]): pakety starého zvuku sa z fronty
//!   zahodia (obraz vo fronte ostane – bez prerušenia), vráti sa poloha prehrávania zvuku (posledný vybraný paket)
//!   a pakety nového zvuku sa do fronty **vkladajú podľa času** medzi pakety obrazu, kým nedobehnú koniec fronty.
//! - **H104 – budík a zastavenie** (chladná krabička): kontajner, ktorý v tomto vlákne čaká na sieť (HLS na živom
//!   okraji čaká na ďalšie načítanie zoznamu, obnova po výpadku na ďalší pokus), ohlási čas, kedy má zmysel skúsiť
//!   znova (`budik`) – vlákno dovtedy spí (najviac [`NAJDLHSI_BUDIK`]; príkaz, zastavenie a žiadosť o iný zvuk
//!   ho zobudia skôr). Bez budíka ako doteraz o 20 ms. Sťahovanie v tomto vlákne sa medzi opakovaniami pýta
//!   `zastavene` – po Stop alebo prepnutí stanice už nič nesťahuje súbežne s novou stanicou.
//! - **H106 – vlákna zvuku** (`crate::zvuk_vlakno`): samostatný zvuk živého HLS sa sťahuje vo vlastnom vlákne.
//!   Vlákno „lyra-prud“ ho pozná ako dieťa – Stop ho zastaví hneď (aj keď „lyra-prud“ práve čaká na sieť) a
//!   dieťa môže „lyra-prud“ zobudiť (prišiel zvuk, na ktorý obraz čaká), inak vlákno spí na budík.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use orchidea_jadro::{Chyba, Vysledok};
use orchidea_media::Kapitola;
use orchidea_media::cas::na_ns;
use orchidea_media::kontajner::{FormatKontajnera, Kontajner, Posun};
use orchidea_media::znacky::Znacky;
use orchidea_media::{Paket, Stopa};

/// Budenie slučky volajúceho.
pub type Budic = Arc<dyn Fn() + Send + Sync>;

/// Nastavenie vlákna.
#[derive(Clone)]
pub struct VolbyVlakna {
    /// rozpočet fronty paketov v bajtoch (vyrovnávacia pamäť dopredu)
    pub najviac_bajtov: usize,
    /// najviac paketov vo fronte (ochrana pri veľmi malých paketoch)
    pub najviac_paketov: usize,
    /// najdlhšie čakanie [`Kontajner::posun`] na skutočný čas posunu
    pub cakanie_posunu: Duration,
    pub budic: Option<Budic>,
}

impl std::fmt::Debug for VolbyVlakna {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VolbyVlakna({} B, {} paketov, posun {:?}, budič {})",
            self.najviac_bajtov,
            self.najviac_paketov,
            self.cakanie_posunu,
            self.budic.is_some()
        )
    }
}

impl Default for VolbyVlakna {
    fn default() -> Self {
        VolbyVlakna {
            najviac_bajtov: crate::rozpocet::NAJMENSI_ROZPOCET,
            najviac_paketov: 100_000,
            cakanie_posunu: Duration::from_millis(50),
            budic: None,
        }
    }
}

/// Naplnenie fronty (pre ukazovateľ „načítava sa“ a pre zberač).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StavFronty {
    pub bajtov: usize,
    pub paketov: usize,
    /// koľko ns média je vo fronte dopredu (najmenej zo stôp s časom); `None` = zatiaľ nevedno
    pub dopredu_ns: Option<i64>,
    /// vlákno prečítalo súbor do konca (alebo skončilo chybou)
    pub koniec: bool,
}

/// Údaje kontajnera zistené pri otvorení.
#[derive(Debug)]
struct Udaje {
    format: FormatKontajnera,
    stopy: Vec<Stopa>,
    trvanie_ns: Option<i64>,
    zaciatok_ns: Option<i64>,
    znacky: Option<Znacky>,
    kapitoly: Vec<Kapitola>,
}

#[derive(Default)]
struct Stav {
    udaje: Option<Vysledok<Udaje>>,
    fronta: VecDeque<Paket>,
    bajtov: usize,
    /// fronta dosiahla rozpočet – vlákno spí do poklesu pod 3/4
    nasytene: bool,
    generacia: u64,
    prikaz: Option<(u64, i64, Posun)>,
    posun: Option<(u64, Vysledok<i64>)>,
    koniec: bool,
    chyba: Option<Chyba>,
    /// H456: koniec je chybou (od otvorenia alebo posledného posunu) – paket po nej koniec nezruší a ďalšia chyba
    /// sa neohlási znova
    po_chybe: bool,
    /// živý prúd čaká na údaje zo siete
    caka: bool,
    /// H104: do kedy čakať (budík kontajnera); `None` = skúsiť znova o 20 ms
    caka_do: Option<Instant>,
    /// H104: zobudiť vlákno hneď (žiadosť o iný zvuk – [`FrontaZvuku::zobud`])
    budenie: bool,
    /// **H451:** žiadosť o iný zvuk ([`FrontaZvuku::zobud`]) – vlákno zavolá kontajner aj pri plnej fronte a po
    /// konci súboru (inak sa žiadosť vybavila až po poklese fronty pod 3/4 – pri rozpočte 128 MiB desiatky sekúnd)
    ziadost_zvuku: bool,
    /// posledné [`Kontajner::dalsi_paket`] volajúceho vrátilo `None` (fronta bola prázdna)
    naposledy_nic: bool,
    zastav: bool,
    /// čas posledného vloženého a vybraného paketu stopy (ns) – pre [`StavFronty::dopredu_ns`]
    vlozeny_ns: Vec<Option<i64>>,
    vybraty_ns: Vec<Option<i64>>,
    /// H80: stopy, ktorých pakety sa po prepnutí zvuku vkladajú do fronty podľa času (prázdne = na koniec)
    podla_casu: Vec<usize>,
    /// H80: od tohto miesta fronty hľadať miesto ďalšieho vloženého paketu (časy nového zvuku rastú)
    vlozit_od: usize,
}

struct Spolocne {
    stav: Mutex<Stav>,
    /// budí vlákno (miesto vo fronte, príkaz, zastavenie)
    vlakno: Condvar,
    /// budí volajúceho (otvorenie, výsledok posunu)
    volajuci: Condvar,
    budic: Option<Budic>,
    /// H104: kópia `Stav::zastav` bez zámku – pre sťahovanie v tomto vlákne ([`zastavene`])
    zastavene: Arc<AtomicBool>,
    /// H106: vlákna zvuku spustené z tohto vlákna – zastavia sa s ním
    deti: Mutex<Vec<Weak<dyn Zastavitelne>>>,
}

/// **H106:** vlákno, ktoré sa zastaví spolu s vláknom „lyra-prud“, ktoré ho spustilo (vlákno zvuku).
pub(crate) trait Zastavitelne: Send + Sync {
    fn zastav(&self);
}

impl Spolocne {
    fn zamkni(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Zastaví vlákno (zahodenie kontajnera alebo otvárania).
    fn zastav(&self) {
        self.zamkni().zastav = true;
        self.zastavene.store(true, Ordering::Release);
        self.vlakno.notify_all();
        // H106: vlákna zvuku hneď (toto vlákno môže práve čakať na sieť a zahodí ich až potom)
        let deti = std::mem::take(&mut *self.deti.lock().unwrap_or_else(|e| e.into_inner()));
        for d in deti.iter().filter_map(Weak::upgrade) {
            d.zastav();
        }
    }

    fn zobud(&self) {
        if let Some(b) = &self.budic {
            b();
        }
    }
}

/// Prebiehajúce otvorenie kontajnera vo vlákne.
pub struct Otvaranie {
    sp: Option<Arc<Spolocne>>,
    volby: VolbyVlakna,
}

impl std::fmt::Debug for Otvaranie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Otvaranie({:?})", self.volby)
    }
}

impl Otvaranie {
    /// Spustí vlákno: `otvor` otvorí kontajner (vo vlákne – smie čakať na sieť) a vlákno potom plní frontu.
    pub fn spusti<F>(otvor: F, volby: VolbyVlakna) -> Vysledok<Otvaranie>
    where
        F: FnOnce() -> Vysledok<Box<dyn Kontajner>> + Send + 'static,
    {
        let sp = Arc::new(Spolocne {
            stav: Mutex::new(Stav::default()),
            vlakno: Condvar::new(),
            volajuci: Condvar::new(),
            budic: volby.budic.clone(),
            zastavene: Arc::new(AtomicBool::new(false)),
            deti: Mutex::new(Vec::new()),
        });
        let (s, v) = (sp.clone(), volby.clone());
        std::thread::Builder::new()
            .name("lyra-prud".into())
            .spawn(move || beh(s, otvor, v))
            .map_err(|e| Chyba::VstupVystup(format!("vlákno lyra-prud: {e}")))?;
        Ok(Otvaranie { sp: Some(sp), volby })
    }

    /// Bez čakania: `None` = ešte sa otvára.
    pub fn hotove(&mut self) -> Option<Vysledok<KontajnerVoVlakne>> {
        let sp = self.sp.as_ref()?;
        let u = sp.zamkni().udaje.take()?;
        let sp = self.sp.take()?;
        Some(u.map(|udaje| self.kontajner(sp, udaje)))
    }

    /// Počká na otvorenie najviac `najdlhsie` (nástroje, skúšky; slučka KLÍČA používa [`Otvaranie::hotove`]).
    pub fn cakaj(mut self, najdlhsie: Duration) -> Vysledok<KontajnerVoVlakne> {
        let Some(sp) = self.sp.clone() else {
            return Err(Chyba::Chybajuce("otvorenie už skončilo".into()));
        };
        let g = sp.zamkni();
        let (mut g, _) = sp
            .volajuci
            .wait_timeout_while(g, najdlhsie, |s| s.udaje.is_none())
            .unwrap_or_else(|e| e.into_inner());
        let Some(u) = g.udaje.take() else {
            return Err(Chyba::VstupVystup(format!("otvorenie trvá dlhšie ako {najdlhsie:?}")));
        };
        drop(g);
        self.sp = None;
        u.map(|udaje| self.kontajner(sp, udaje))
    }

    fn kontajner(&self, sp: Arc<Spolocne>, udaje: Udaje) -> KontajnerVoVlakne {
        KontajnerVoVlakne { sp, udaje, volby: self.volby.clone() }
    }
}

impl Drop for Otvaranie {
    fn drop(&mut self) {
        if let Some(sp) = self.sp.take() {
            sp.zastav();
        }
    }
}

/// H104: najdlhšie spanie vlákna na budík kontajnera (poistka – príkaz a zastavenie ho zobudia skôr).
pub const NAJDLHSI_BUDIK: Duration = Duration::from_secs(10);
/// Čakanie živého prúdu bez budíka (kontajner nevie, kedy prídu údaje).
const CAKANIE_BEZ_BUDIKA: Duration = Duration::from_millis(20);

thread_local! {
    /// H104: najskorší čas, keď má zmysel znova volať `dalsi_paket` (ohlási ho kontajner v tomto vlákne)
    static BUDIK: Cell<Option<Instant>> = const { Cell::new(None) };
    /// H104: zastavenie vlákna „lyra-prud“ (H106: aj vlákna zvuku), v ktorom beží tento kód (inde `None`)
    static ZASTAVENIE: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
    /// H106: vlákno „lyra-prud“, v ktorom beží tento kód (inde `None`) – pre vlákna zvuku
    static RODIC: RefCell<Option<Weak<Spolocne>>> = const { RefCell::new(None) };
}

/// **H106:** spojenie s vláknom „lyra-prud“ pre vlákno zvuku, ktoré z neho vzniklo: budenie a zastavenie.
#[derive(Clone)]
pub(crate) struct Rodic(Weak<Spolocne>);

impl std::fmt::Debug for Rodic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rodic({})", self.0.strong_count() > 0)
    }
}

impl Rodic {
    /// Vlákno „lyra-prud“, v ktorom beží volajúci (`None` mimo neho – napr. skúšky bez vlákna).
    pub(crate) fn tohto_vlakna() -> Option<Rodic> {
        RODIC.with(|r| r.borrow().clone()).map(Rodic)
    }

    /// Zobudí vlákno, ak spí na budík (prišiel zvuk, na ktorý obraz čaká; otvorilo sa iné vydanie). Príznak pod
    /// zámkom – zobudenie sa nestratí, ani keď vlákno práve číta.
    pub(crate) fn zobud(&self) {
        if let Some(sp) = self.0.upgrade() {
            sp.zamkni().budenie = true;
            sp.vlakno.notify_all();
        }
    }

    /// Dieťa sa zastaví spolu s týmto vláknom (už zastavené vlákno → hneď).
    pub(crate) fn pridaj_dieta(&self, d: Weak<dyn Zastavitelne>) {
        let Some(sp) = self.0.upgrade() else {
            if let Some(d) = d.upgrade() {
                d.zastav();
            }
            return;
        };
        {
            let mut deti = sp.deti.lock().unwrap_or_else(|e| e.into_inner());
            deti.retain(|x| x.strong_count() > 0);
            deti.push(d.clone());
        }
        // zastavenie medzi tým (zoznam detí si zobralo skôr, ako sme sa pridali)
        if sp.zastavene.load(Ordering::Acquire)
            && let Some(d) = d.upgrade()
        {
            d.zastav();
        }
    }
}

/// **H106:** vlákno zvuku: `zastavene` a `spi` v ňom sa pýtajú tohto príznaku.
pub(crate) fn nastav_zastavenie(a: Arc<AtomicBool>) {
    ZASTAVENIE.with(|z| *z.borrow_mut() = Some(a));
}

/// **H106:** budík kontajnera v tomto vlákne (zoberie ho) – vlákno zvuku spí do neho.
pub(crate) fn vezmi_budik() -> Option<Instant> {
    BUDIK.with(Cell::take)
}

/// **H104:** kontajner čaká na sieť do času `t` (ďalšie načítanie živého zoznamu, ďalší pokus obnovy) – vlákno
/// „lyra-prud“ dovtedy spí, ak `dalsi_paket` vráti „čakám na údaje“. Viac volaní za jedno kolo = najskorší čas.
/// Mimo vlákna nič nerobí.
pub(crate) fn budik(t: Instant) {
    BUDIK.with(|b| b.set(Some(b.get().map_or(t, |x| x.min(t)))));
}

/// **H104:** vlákno „lyra-prud“, v ktorom beží volajúci, už nemá pokračovať (Stop, prepnutie stanice) – opakovanie
/// sťahovania má skončiť hneď. Mimo vlákna vždy `false`.
pub(crate) fn zastavene() -> bool {
    ZASTAVENIE.with(|z| z.borrow().as_ref().is_some_and(|a| a.load(Ordering::Acquire)))
}

/// **H104:** chladné čakanie `d` po kúskoch (najviac 250 ms), ktoré skončí hneď po [`zastavene`]; `false` =
/// zastavené.
pub(crate) fn spi(d: Duration) -> bool {
    let do_kedy = Instant::now() + d;
    loop {
        if zastavene() {
            return false;
        }
        let teraz = Instant::now();
        if teraz >= do_kedy {
            return true;
        }
        std::thread::sleep((do_kedy - teraz).min(Duration::from_millis(250)));
    }
}

fn naplnene(st: &Stav, v: &VolbyVlakna) -> bool {
    st.bajtov >= v.najviac_bajtov || st.fronta.len() >= v.najviac_paketov
}

/// **H456 (posudok Fable N2):** kým nový zvuk po prepnutí dobieha koniec fronty (pakety sa vkladajú podľa času,
/// [`FrontaZvuku::vymen_stopy`]), fronta sa za rozpočtom neoznačí za nasýtenú – inak by pri vydaní s vyšším tokom
/// (AAC → E-AC-3) vlákno zaspalo s novým zvukom len na začiatku fronty a obraz za ním by sa hral bez zvuku, kým
/// fronta neklesne pod 3/4. Dobiehanie je ohraničené predstihom obrazu; tvrdý strop: rozpočet + štvrtina rozpočtu
/// (najviac [`NAJVIAC_NAD_ROZPOCET`]).
const NAJVIAC_NAD_ROZPOCET: usize = 64 << 20;

fn nad_stropom(st: &Stav, v: &VolbyVlakna) -> bool {
    let strop = v.najviac_bajtov.saturating_add((v.najviac_bajtov / 4).min(NAJVIAC_NAD_ROZPOCET));
    st.bajtov >= strop || st.fronta.len() >= v.najviac_paketov.saturating_add(v.najviac_paketov / 4)
}

fn pod_tromi_stvrtinami(st: &Stav, v: &VolbyVlakna) -> bool {
    st.bajtov < v.najviac_bajtov / 4 * 3 && st.fronta.len() < v.najviac_paketov / 4 * 3
}

fn cas_paketu(stopy: &[Stopa], p: &Paket) -> Option<i64> {
    na_ns(p.pts.or(p.dts)?, stopy.get(p.stopa)?.zakladna)
}

/// Telo vlákna.
fn beh<F>(sp: Arc<Spolocne>, otvor: F, v: VolbyVlakna)
where
    F: FnOnce() -> Vysledok<Box<dyn Kontajner>>,
{
    ZASTAVENIE.with(|z| *z.borrow_mut() = Some(sp.zastavene.clone()));
    RODIC.with(|r| *r.borrow_mut() = Some(Arc::downgrade(&sp)));
    let mut k = match otvor() {
        Ok(k) => k,
        Err(e) => {
            sp.zamkni().udaje = Some(Err(e));
            sp.volajuci.notify_all();
            sp.zobud();
            return;
        }
    };
    let stopy = k.stopy().to_vec();
    {
        let mut st = sp.zamkni();
        st.vlozeny_ns = vec![None; stopy.len()];
        st.vybraty_ns = vec![None; stopy.len()];
        st.udaje = Some(Ok(Udaje {
            format: k.format(),
            stopy: stopy.clone(),
            trvanie_ns: k.trvanie_ns(),
            zaciatok_ns: k.zaciatok_ns(),
            znacky: k.znacky().cloned(),
            kapitoly: k.kapitoly().to_vec(),
        }));
    }
    sp.volajuci.notify_all();
    sp.zobud();
    loop {
        let (prikaz, generacia) = {
            let mut st = sp.zamkni();
            loop {
                if st.zastav {
                    return;
                }
                if st.prikaz.is_some() {
                    break;
                }
                // H451: žiadosť o iný zvuk – kontajner ju vybaví v najbližšom `dalsi_paket` (jeden paket nad
                // rozpočet nevadí; po prepnutí sa starý zvuk z fronty zahodí)
                if std::mem::take(&mut st.ziadost_zvuku) {
                    st.budenie = false;
                    break;
                }
                if st.nasytene || st.koniec {
                    st = sp.vlakno.wait(st).unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                if st.caka {
                    // živý prúd bez nových údajov: skúsi znova o chvíľu – H104: v čase budíka kontajnera (alebo
                    // hneď po príkaze, zastavení a žiadosti o iný zvuk)
                    let cakat = st.caka_do.take().map_or(CAKANIE_BEZ_BUDIKA, |t| {
                        t.saturating_duration_since(Instant::now()).min(NAJDLHSI_BUDIK)
                    });
                    if !st.budenie && !cakat.is_zero() {
                        st = sp.vlakno.wait_timeout(st, cakat).unwrap_or_else(|e| e.into_inner()).0;
                    }
                    st.budenie = false;
                    st.caka = false;
                    continue;
                }
                break;
            }
            (st.prikaz.take(), st.generacia)
        };
        if let Some((g, ciel, sposob)) = prikaz {
            let r = k.posun(ciel, sposob);
            {
                let mut st = sp.zamkni();
                if st.generacia == g {
                    if let Err(e) = &r {
                        st.chyba = Some(e.clone());
                        st.koniec = true;
                        st.po_chybe = true;
                    }
                    st.posun = Some((g, r));
                }
            }
            sp.volajuci.notify_all();
            sp.zobud();
            continue;
        }
        BUDIK.with(|b| b.set(None));
        let r = k.dalsi_paket();
        let caka = matches!(r, Ok(None)) && k.caka_na_udaje();
        let caka_do = BUDIK.with(Cell::take);
        let mut budit = false;
        {
            let mut st = sp.zamkni();
            if st.generacia != generacia {
                // počas čítania prišiel posun – paket patrí pred posun
                continue;
            }
            match r {
                Ok(Some(p)) => {
                    if let Some(t) = cas_paketu(&stopy, &p) {
                        let s = &mut *st;
                        if let Some(a) = s.vlozeny_ns.get_mut(p.stopa) {
                            *a = Some(a.map_or(t, |a| a.max(t)));
                        }
                        // prvý paket stopy od otvorenia alebo posunu = poloha prehrávania, kým sa nič nevybralo
                        if let Some(b) = s.vybraty_ns.get_mut(p.stopa)
                            && b.is_none()
                        {
                            *b = Some(t);
                        }
                    }
                    budit = st.fronta.is_empty();
                    // H451: po konci súboru prišiel paket (nový zvuk po prepnutí) – vlákno pokračuje; H456 (Fable
                    // N8): nie po chybe (chybu si volajúci už mohol vziať – vlákno by čítalo ďalej a ohlásilo ju znova)
                    if !st.po_chybe {
                        st.koniec = false;
                    }
                    st.bajtov += p.data.len();
                    vloz(&mut st, &stopy, p);
                    // H456 (Fable N2): kým nový zvuk dobieha, nie nasýtené (do tvrdého stropu)
                    if naplnene(&st, &v) && (st.podla_casu.is_empty() || nad_stropom(&st, &v)) {
                        st.nasytene = true;
                    }
                }
                Ok(None) if caka => {
                    st.caka = true;
                    st.caka_do = caka_do;
                }
                Ok(None) => {
                    st.koniec = true;
                    budit = true;
                }
                Err(e) => {
                    // H456 (Fable N8): chyba sa ohlási raz (ďalšie volanie po žiadosti o zvuk ju môže zopakovať)
                    if !st.po_chybe {
                        st.chyba = Some(e);
                        budit = true;
                    }
                    st.po_chybe = true;
                    st.koniec = true;
                }
            }
        }
        if budit {
            sp.zobud();
        }
    }
}

/// H80: paket do fronty – na koniec, alebo (po prepnutí zvuku, [`FrontaZvuku::vymen_stopy`]) podľa času medzi
/// pakety ostatných stôp. Časy nového zvuku rastú, preto sa hľadá od miesta posledného vloženia (spolu najviac raz
/// cez frontu). Keď paket patrí za koniec fronty, nový zvuk dobehol a ďalej sa pridáva na koniec.
fn vloz(st: &mut Stav, stopy: &[Stopa], p: Paket) {
    if !st.podla_casu.is_empty()
        && st.podla_casu.contains(&p.stopa)
        && let Some(t) = cas_paketu(stopy, &p)
    {
        let mut j = st.vlozit_od.min(st.fronta.len());
        while j < st.fronta.len() && cas_paketu(stopy, &st.fronta[j]).is_none_or(|x| x <= t) {
            j += 1;
        }
        if j < st.fronta.len() {
            st.fronta.insert(j, p);
            st.vlozit_od = j + 1;
            return;
        }
        st.podla_casu.clear();
    }
    st.fronta.push_back(p);
}

/// H80: zásah do fronty pri prepnutí zvuku za behu (volá ho kontajner vo vlákne – [`crate::volba_zvuku`]).
pub trait FrontaZvuku: Send + Sync {
    /// Zahodí z fronty pakety stôp `stopy` a vráti polohu prehrávania týchto stôp – čas posledného paketu, ktorý
    /// už volajúci (jadro) vybral (ns; `None` = zatiaľ nič). Ďalšie pakety týchto stôp sa vložia podľa času.
    fn vymen_stopy(&self, stopy: &[usize]) -> Option<i64>;

    /// Poloha prehrávania stôp `stopy` bez zásahu (ns) – na výber segmentu pred [`FrontaZvuku::vymen_stopy`].
    fn poloha(&self, stopy: &[usize]) -> Option<i64>;

    /// H104: zobudí vlákno, ktoré spí na budík kontajnera (žiadosť o iný zvuk sa vybaví hneď, nie až pri ďalšom
    /// načítaní zoznamu).
    fn zobud(&self) {}

    /// **H456:** smie vedľajšie sťahovanie v tom istom spojení (titulky HLS) teraz poslať požiadavku? Áno, keď má
    /// fronta zásobu aspoň `ns` (najmenej zo stôp), je plná (vlákno spí), prečítala súbor do konca alebo živý prúd
    /// čaká na údaje. Predvolene áno (fronta bez vlákna – skúšky).
    fn ma_zasobu(&self, _ns: i64) -> bool {
        true
    }
}

/// H80: zásah do fronty [`KontajnerVoVlakne`] ([`KontajnerVoVlakne::zasah_fronty`]).
#[derive(Clone)]
pub struct ZasahFronty(Arc<Spolocne>);

impl std::fmt::Debug for ZasahFronty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ZasahFronty")
    }
}

impl FrontaZvuku for ZasahFronty {
    fn zobud(&self) {
        // príznak pod zámkom – zobudenie sa nestratí, ani keď vlákno práve číta
        let mut st = self.0.zamkni();
        st.budenie = true;
        st.ziadost_zvuku = true;
        drop(st);
        self.0.vlakno.notify_all();
    }

    fn ma_zasobu(&self, ns: i64) -> bool {
        let st = self.0.zamkni();
        if st.koniec || st.nasytene || st.caka {
            return true;
        }
        dopredu_ns(&st).is_some_and(|d| d >= ns)
    }

    fn poloha(&self, stopy: &[usize]) -> Option<i64> {
        let st = self.0.zamkni();
        stopy.iter().filter_map(|&s| st.vybraty_ns.get(s).copied().flatten()).max()
    }

    fn vymen_stopy(&self, stopy: &[usize]) -> Option<i64> {
        let mut st = self.0.zamkni();
        let t = stopy.iter().filter_map(|&s| st.vybraty_ns.get(s).copied().flatten()).max();
        let mut zahodene = 0usize;
        st.fronta.retain(|p| {
            let von = stopy.contains(&p.stopa);
            if von {
                zahodene += p.data.len();
            }
            !von
        });
        st.bajtov = st.bajtov.saturating_sub(zahodene);
        for &s in stopy {
            if let Some(v) = st.vlozeny_ns.get_mut(s) {
                *v = t;
            }
        }
        st.podla_casu = stopy.to_vec();
        st.vlozit_od = 0;
        // fronta sa zmenšila – vlákno smie čítať (nasýtenie sa nastaví znova pri ďalšom pakete)
        st.nasytene = false;
        drop(st);
        self.0.vlakno.notify_all();
        t
    }
}

/// Kontajner, ktorého čítačka beží vo vlákne – pre jadro r5 bez čakania.
pub struct KontajnerVoVlakne {
    sp: Arc<Spolocne>,
    udaje: Udaje,
    volby: VolbyVlakna,
}

impl std::fmt::Debug for KontajnerVoVlakne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "KontajnerVoVlakne({:?}, {} stôp, {:?})",
            self.udaje.format,
            self.udaje.stopy.len(),
            self.stav_fronty()
        )
    }
}

impl KontajnerVoVlakne {
    /// H80: zásah do fronty pre prepnutie zvuku za behu ([`FrontaZvuku`]).
    pub fn zasah_fronty(&self) -> ZasahFronty {
        ZasahFronty(self.sp.clone())
    }

    /// Naplnenie fronty.
    pub fn stav_fronty(&self) -> StavFronty {
        stav_fronty(&self.sp)
    }
}

fn dopredu_ns(st: &Stav) -> Option<i64> {
    st.vlozeny_ns.iter().zip(&st.vybraty_ns).filter_map(|(a, b)| Some((*a)? - (*b)?)).min().map(|d| d.max(0))
}

fn stav_fronty(sp: &Spolocne) -> StavFronty {
    let st = sp.zamkni();
    StavFronty { bajtov: st.bajtov, paketov: st.fronta.len(), dopredu_ns: dopredu_ns(&st), koniec: st.koniec }
}

impl ZasahFronty {
    /// **H303:** naplnenie fronty aj po odovzdaní kontajnera prehrávaču (poistka siete pri 4K – zásobník sa
    /// vyprázdňuje, kým linka 100 Mb/s nestíha).
    pub fn stav(&self) -> StavFronty {
        stav_fronty(&self.0)
    }
}

impl Drop for KontajnerVoVlakne {
    fn drop(&mut self) {
        self.sp.zastav();
    }
}

impl Kontajner for KontajnerVoVlakne {
    fn format(&self) -> FormatKontajnera {
        self.udaje.format
    }

    fn stopy(&self) -> &[Stopa] {
        &self.udaje.stopy
    }

    fn trvanie_ns(&self) -> Option<i64> {
        self.udaje.trvanie_ns
    }

    fn zaciatok_ns(&self) -> Option<i64> {
        self.udaje.zaciatok_ns
    }

    fn znacky(&self) -> Option<&Znacky> {
        self.udaje.znacky.as_ref()
    }

    fn kapitoly(&self) -> &[Kapitola] {
        &self.udaje.kapitoly
    }

    fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
        let mut st = self.sp.zamkni();
        if let Some(p) = st.fronta.pop_front() {
            st.bajtov -= p.data.len();
            st.naposledy_nic = false;
            st.vlozit_od = st.vlozit_od.saturating_sub(1);
            if let Some(t) = cas_paketu(&self.udaje.stopy, &p)
                && let Some(b) = st.vybraty_ns.get_mut(p.stopa)
            {
                *b = Some(t);
            }
            if st.nasytene && pod_tromi_stvrtinami(&st, &self.volby) {
                st.nasytene = false;
                drop(st);
                self.sp.vlakno.notify_one();
            }
            return Ok(Some(p));
        }
        st.naposledy_nic = true;
        match st.chyba.take() {
            Some(e) => Err(e),
            None => Ok(None),
        }
    }

    fn caka_na_udaje(&self) -> bool {
        let st = self.sp.zamkni();
        if st.fronta.is_empty() {
            !st.koniec
        } else {
            // medzi `None` a touto otázkou vlákno doplnilo frontu (a možno aj skončilo) – posledné `None` nebol
            // koniec; bez predošlého `None` sa nečaká (fronta má pakety)
            st.naposledy_nic
        }
    }

    fn posun(&mut self, ciel_ns: i64, sposob: Posun) -> Vysledok<i64> {
        let mut st = self.sp.zamkni();
        st.generacia += 1;
        let g = st.generacia;
        st.fronta.clear();
        st.bajtov = 0;
        st.nasytene = false;
        st.koniec = false;
        st.chyba = None;
        st.po_chybe = false;
        st.caka = false;
        st.naposledy_nic = false;
        st.posun = None;
        st.prikaz = Some((g, ciel_ns, sposob));
        st.vlozeny_ns.iter_mut().for_each(|t| *t = None);
        st.vybraty_ns.iter_mut().for_each(|t| *t = None);
        st.podla_casu.clear();
        st.vlozit_od = 0;
        self.sp.vlakno.notify_all();
        let do_kedy = Instant::now() + self.volby.cakanie_posunu;
        loop {
            if let Some((pg, _)) = &st.posun
                && *pg == g
            {
                let r = st.posun.take().map_or(Ok(ciel_ns), |(_, r)| r);
                if r.is_err() {
                    // chyba sa vracia tu – nie znova z ďalšieho paketu
                    st.chyba = None;
                }
                return r;
            }
            let zostava = do_kedy.saturating_duration_since(Instant::now());
            if zostava.is_zero() {
                // vlákno ešte posúva (napr. čaká na sieť) – skutočný čas ukáže prvý dekódovaný blok
                return Ok(ciel_ns);
            }
            st = self.sp.volajuci.wait_timeout(st, zostava).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::Kodek;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Skúšobný kontajner: pakety po 1 ms (zvuk, 1000 tikov/s), voliteľné čakanie na sieť a chyba.
    struct Skusobny {
        stopy: Vec<Stopa>,
        n: usize,
        i: usize,
        velkost: usize,
        /// po každom pakete `zivy` razy „zatiaľ nič“ (živý prúd)
        zivy: usize,
        cakanie: usize,
        chyba_na: Option<usize>,
        /// spomalenie čítania (sieť)
        pomaly: Duration,
        zaniknuty: Arc<AtomicBool>,
        citani: Arc<AtomicUsize>,
    }

    impl Drop for Skusobny {
        fn drop(&mut self) {
            self.zaniknuty.store(true, Ordering::Release);
        }
    }

    impl std::fmt::Debug for Skusobny {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "Skusobny({})", self.i)
        }
    }

    impl Kontajner for Skusobny {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Adts
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            Some(self.n as i64 * 1_000_000)
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            self.citani.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(self.pomaly);
            if self.chyba_na == Some(self.i) {
                return Err(Chyba::PoskodeneData("skúšobná chyba".into()));
            }
            if self.i >= self.n {
                return Ok(None);
            }
            if self.cakanie > 0 {
                self.cakanie -= 1;
                return Ok(None);
            }
            self.cakanie = self.zivy;
            let p = Paket {
                stopa: 0,
                data: vec![self.i as u8; self.velkost],
                pts: Some(self.i as i64),
                klucovy: true,
                pozicia: self.i as u64,
                ..Paket::default()
            };
            self.i += 1;
            Ok(Some(p))
        }
        fn caka_na_udaje(&self) -> bool {
            self.zivy > 0 && self.i < self.n
        }
        fn posun(&mut self, ciel_ns: i64, _: Posun) -> Vysledok<i64> {
            std::thread::sleep(self.pomaly);
            if ciel_ns < 0 {
                return Err(Chyba::MimoRozsahu("pred začiatkom".into()));
            }
            self.i = ((ciel_ns / 1_000_000) as usize).min(self.n);
            Ok(self.i as i64 * 1_000_000)
        }
    }

    struct Pripravy {
        zaniknuty: Arc<AtomicBool>,
        citani: Arc<AtomicUsize>,
    }

    fn skusobny(n: usize, velkost: usize) -> (Skusobny, Pripravy) {
        let zaniknuty = Arc::new(AtomicBool::new(false));
        let citani = Arc::new(AtomicUsize::new(0));
        let k = Skusobny {
            stopy: vec![Stopa::nova(1, Kodek::Aac, Zlomok::novy(1, 1000).unwrap())],
            n,
            i: 0,
            velkost,
            zivy: 0,
            cakanie: 0,
            chyba_na: None,
            pomaly: Duration::ZERO,
            zaniknuty: zaniknuty.clone(),
            citani: citani.clone(),
        };
        (k, Pripravy { zaniknuty, citani })
    }

    fn spusti(k: Skusobny, volby: VolbyVlakna) -> KontajnerVoVlakne {
        Otvaranie::spusti(move || Ok(Box::new(k) as Box<dyn Kontajner>), volby)
            .unwrap()
            .cakaj(Duration::from_secs(10))
            .unwrap()
    }

    /// Všetky pakety až do konca (čaká, kým vlákno dočíta).
    fn vsetky(k: &mut KontajnerVoVlakne) -> Vysledok<Vec<Paket>> {
        let mut v = Vec::new();
        let zaciatok = Instant::now();
        loop {
            match k.dalsi_paket()? {
                Some(p) => v.push(p),
                None if k.caka_na_udaje() => {
                    assert!(zaciatok.elapsed() < Duration::from_secs(20), "vlákno sa zaseklo");
                    std::thread::sleep(Duration::from_micros(200));
                }
                None => return Ok(v),
            }
        }
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn vsetky_pakety_v_poradi() {
        let (k, _) = skusobny(5000, 100);
        let mut kv = spusti(k, VolbyVlakna::default());
        assert_eq!(kv.stopy().len(), 1);
        assert_eq!(kv.trvanie_ns(), Some(5_000_000_000));
        let v = vsetky(&mut kv).unwrap();
        assert_eq!(v.len(), 5000);
        assert!(v.iter().enumerate().all(|(i, p)| p.pts == Some(i as i64)));
        assert!(!kv.caka_na_udaje());
        assert!(kv.stav_fronty().koniec);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn rozpocet_fronty_sa_dodrzi_a_vlakno_spi() {
        let (k, pr) = skusobny(100_000, 1000);
        let kv = spusti(k, VolbyVlakna { najviac_bajtov: 64_000, ..VolbyVlakna::default() });
        let zaciatok = Instant::now();
        while kv.stav_fronty().bajtov < 64_000 {
            assert!(zaciatok.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(20));
        let s = kv.stav_fronty();
        assert!(s.bajtov >= 64_000 && s.bajtov <= 65_000, "{s:?}");
        assert_eq!(s.dopredu_ns, Some(63_000_000), "{s:?}");
        let citani = pr.citani.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(pr.citani.load(Ordering::Relaxed), citani, "plná fronta – vlákno nečíta");
    }

    /// **H451 (vlastník 25. 12.: prvé prepnutie jazyka filmu 15–60 s, niekedy vôbec):** žiadosť o iný zvuk
    /// ([`FrontaZvuku::zobud`]) zavolá kontajner aj pri plnej fronte a po konci súboru – predtým vlákno spalo, kým
    /// fronta neklesla pod 3/4 rozpočtu (pri 128 MiB desiatky sekúnd), a po prečítaní celého súboru navždy.
    /// Obyčajné budenie (vlákno zvuku – [`Rodic::zobud`]) plnú frontu nezobudí (žiadne čítanie nad rozpočet).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h451_ziadost_o_zvuk_zobudi_plnu_frontu_aj_po_konci() {
        let (k, pr) = skusobny(100_000, 1000);
        let kv = spusti(k, VolbyVlakna { najviac_bajtov: 64_000, ..VolbyVlakna::default() });
        let zaciatok = Instant::now();
        while kv.stav_fronty().bajtov < 64_000 {
            assert!(zaciatok.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(30));
        let c0 = pr.citani.load(Ordering::Relaxed);
        // budenie bez žiadosti o zvuk – nič
        kv.sp.zamkni().budenie = true;
        kv.sp.vlakno.notify_all();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(pr.citani.load(Ordering::Relaxed), c0, "plná fronta – budenie bez žiadosti nečíta");
        // žiadosť o iný zvuk – jedno volanie kontajnera (tam sa žiadosť vybaví), potom zase spí
        kv.zasah_fronty().zobud();
        let zaciatok = Instant::now();
        while pr.citani.load(Ordering::Relaxed) == c0 {
            assert!(zaciatok.elapsed() < Duration::from_secs(5), "žiadosť o zvuk vlákno nezobudila");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(pr.citani.load(Ordering::Relaxed), c0 + 1, "jedno volanie navyše");

        // po konci súboru (všetko prečítané) – žiadosť kontajner zavolá tiež
        let (k, pr) = skusobny(10, 100);
        let mut kv = spusti(k, VolbyVlakna::default());
        let zaciatok = Instant::now();
        while !kv.stav_fronty().koniec {
            assert!(zaciatok.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        }
        let c0 = pr.citani.load(Ordering::Relaxed);
        kv.zasah_fronty().zobud();
        let zaciatok = Instant::now();
        while pr.citani.load(Ordering::Relaxed) == c0 {
            assert!(zaciatok.elapsed() < Duration::from_secs(5), "žiadosť o zvuk po konci vlákno nezobudila");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(vsetky(&mut kv).unwrap().len(), 10, "pakety ostali, koniec ostal");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn doplna_az_pod_tromi_stvrtinami() {
        let (k, pr) = skusobny(100_000, 1000);
        let mut kv = spusti(k, VolbyVlakna { najviac_bajtov: 100_000, ..VolbyVlakna::default() });
        while kv.stav_fronty().bajtov < 100_000 {
            std::thread::sleep(Duration::from_millis(1));
        }
        let c0 = pr.citani.load(Ordering::Relaxed);
        for _ in 0..20 {
            kv.dalsi_paket().unwrap().unwrap();
        }
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(pr.citani.load(Ordering::Relaxed), c0, "80 % – ešte sa nedopĺňa");
        for _ in 0..10 {
            kv.dalsi_paket().unwrap().unwrap();
        }
        // pod 3/4 (pri 26. pakete) sa vlákno zobudí a dopĺňa, kým nemá rozpočet; posledné odbery môžu prísť až
        // po naplnení (pomalý stroj) – potom fronta ostane mierne pod rozpočtom (nad 3/4 sa nedopĺňa)
        let zaciatok = Instant::now();
        loop {
            let c = pr.citani.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(50));
            if c > c0 && pr.citani.load(Ordering::Relaxed) == c {
                break;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(30), "vlákno nedopĺňa");
        }
        let s = kv.stav_fronty();
        assert!((96_000..=100_000).contains(&s.bajtov), "{s:?}");
        assert_eq!(
            pr.citani.load(Ordering::Relaxed) - c0,
            (s.bajtov - 70_000) / 1000,
            "prečítané = doplnené"
        );
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn posun_zahodi_frontu_a_pokracuje_od_ciela() {
        let (k, _) = skusobny(10_000, 10);
        let mut kv = spusti(k, VolbyVlakna { najviac_bajtov: 5000, ..VolbyVlakna::default() });
        for i in 0..100 {
            loop {
                if let Some(p) = kv.dalsi_paket().unwrap() {
                    assert_eq!(p.pts, Some(i));
                    break;
                }
            }
        }
        let t = kv.posun(7_000_000_000, Posun::KlucovyPred).unwrap();
        assert_eq!(t, 7_000_000_000);
        let v = vsetky(&mut kv).unwrap();
        assert_eq!(v.len(), 3000);
        assert_eq!(v[0].pts, Some(7000));
        assert!(v.windows(2).all(|w| w[1].pts == w[0].pts.map(|t| t + 1)));
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn pomaly_posun_vrati_ciel_a_stare_pakety_sa_zahodia() {
        let (mut k, _) = skusobny(1400, 10);
        k.pomaly = Duration::from_millis(5);
        let mut kv = spusti(k, VolbyVlakna { cakanie_posunu: Duration::ZERO, ..VolbyVlakna::default() });
        std::thread::sleep(Duration::from_millis(30));
        for ciel in [1300, 300, 1200] {
            assert_eq!(kv.posun(ciel * 1_000_000, Posun::Presny).unwrap(), ciel * 1_000_000);
        }
        // po troch posunoch za sebou: len pakety od posledného cieľa
        let v = vsetky(&mut kv).unwrap();
        assert_eq!(v.first().and_then(|p| p.pts), Some(1200));
        assert_eq!(v.len(), 200);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn chyba_po_paketoch_a_chyba_posunu() {
        let (mut k, _) = skusobny(100, 10);
        k.chyba_na = Some(40);
        let mut kv = spusti(k, VolbyVlakna::default());
        let mut n = 0;
        let e = loop {
            match kv.dalsi_paket() {
                Ok(Some(_)) => n += 1,
                Ok(None) => std::thread::sleep(Duration::from_micros(100)),
                Err(e) => break e,
            }
        };
        assert_eq!(n, 40, "najprv pakety pred chybou");
        assert!(e.to_string().contains("skúšobná"));
        assert!(!kv.caka_na_udaje(), "po chybe sa nečaká");
        let (k, _) = skusobny(100, 10);
        let mut kv =
            spusti(k, VolbyVlakna { cakanie_posunu: Duration::from_secs(10), ..VolbyVlakna::default() });
        assert!(kv.posun(-5, Posun::Presny).is_err());
        assert!(matches!(kv.dalsi_paket(), Ok(None)), "chyba posunu sa nevráti druhýkrát");
    }

    /// Vlákno doplní frontu a skončí medzi `None` a otázkou [`Kontajner::caka_na_udaje`] – to nie je koniec.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn nic_a_potom_koniec_s_plnou_frontou() {
        let (mut k, _) = skusobny(10, 10);
        k.pomaly = Duration::from_millis(30);
        let mut kv = spusti(k, VolbyVlakna::default());
        assert!(kv.caka_na_udaje(), "prázdna fronta pred koncom = čaká sa");
        let mut v = Vec::new();
        while v.is_empty() {
            match kv.dalsi_paket().unwrap() {
                Some(p) => v.push(p),
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        assert_eq!(kv.dalsi_paket().unwrap(), None);
        // vlákno medzitým dočíta všetko (10 × 30 ms)
        let zaciatok = Instant::now();
        while !kv.stav_fronty().koniec {
            assert!(zaciatok.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(kv.caka_na_udaje(), "posledné None nebol koniec – fronta má pakety");
        v.extend(vsetky(&mut kv).unwrap());
        assert_eq!(v.len(), 10);
        assert!(!kv.caka_na_udaje());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn zivy_prud_caka_a_nie_je_koniec() {
        let (mut k, _) = skusobny(30, 10);
        k.zivy = 1;
        let mut kv = spusti(k, VolbyVlakna::default());
        let v = vsetky(&mut kv).unwrap();
        assert_eq!(v.len(), 30);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn budic_a_chyba_otvorenia() {
        let budenia = Arc::new(AtomicUsize::new(0));
        let b = budenia.clone();
        let volby = VolbyVlakna {
            budic: Some(Arc::new(move || {
                b.fetch_add(1, Ordering::Relaxed);
            })),
            ..VolbyVlakna::default()
        };
        let (k, _) = skusobny(10, 10);
        let mut kv = spusti(k, volby.clone());
        let _ = vsetky(&mut kv).unwrap();
        // otvorenie, prvý paket do prázdnej fronty, koniec – budenie konca príde po uvoľnení zámku, teda môže prísť
        // tesne po tom, ako čitateľ uvidí koniec (CI Linux x86-64, 63cc907) → počkať najviac 2 s
        let zaciatok = Instant::now();
        while budenia.load(Ordering::Relaxed) < 3 && zaciatok.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(budenia.load(Ordering::Relaxed) >= 3);
        let mut o = Otvaranie::spusti(|| Err(Chyba::Chybajuce("nič".into())), volby).unwrap();
        let zaciatok = Instant::now();
        let r = loop {
            if let Some(r) = o.hotove() {
                break r;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(r.is_err());
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn zahodenie_zastavi_vlakno() {
        let (k, pr) = skusobny(1_000_000, 10);
        let kv = spusti(k, VolbyVlakna { najviac_bajtov: 1000, ..VolbyVlakna::default() });
        drop(kv);
        let zaciatok = Instant::now();
        while !pr.zaniknuty.load(Ordering::Acquire) {
            assert!(zaciatok.elapsed() < Duration::from_secs(10), "vlákno nezaniklo");
            std::thread::sleep(Duration::from_millis(1));
        }
        // nedokončené otvorenie tiež
        let (mut k, pr) = skusobny(10, 10);
        k.pomaly = Duration::from_millis(1);
        let o = Otvaranie::spusti(
            move || {
                std::thread::sleep(Duration::from_millis(20));
                Ok(Box::new(k) as Box<dyn Kontajner>)
            },
            VolbyVlakna::default(),
        )
        .unwrap();
        drop(o);
        let zaciatok = Instant::now();
        while !pr.zaniknuty.load(Ordering::Acquire) {
            assert!(zaciatok.elapsed() < Duration::from_secs(10), "vlákno nezaniklo");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// H456: obraz (stopa 0, 40 ms, `obraz` B) a zvuk (stopa 1, 20 ms) prekladané podľa času do 60 s; po prepnutí
    /// (`prepni` = poloha zvuku) nový zvuk od nasledujúceho rámca s `nasobok`-krát väčšími paketmi.
    struct DvaPrudy {
        stopy: Vec<Stopa>,
        tv: i64,
        ta: i64,
        obraz: usize,
        zvuk: usize,
        nasobok: usize,
        prepni: Arc<Mutex<Option<i64>>>,
        citani: Arc<AtomicUsize>,
        chyba_po: Option<usize>,
    }

    impl std::fmt::Debug for DvaPrudy {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "DvaPrudy({}, {})", self.tv, self.ta)
        }
    }

    impl Kontajner for DvaPrudy {
        fn format(&self) -> FormatKontajnera {
            FormatKontajnera::Adts
        }
        fn stopy(&self) -> &[Stopa] {
            &self.stopy
        }
        fn trvanie_ns(&self) -> Option<i64> {
            Some(60_000_000_000)
        }
        fn dalsi_paket(&mut self) -> Vysledok<Option<Paket>> {
            let n = self.citani.fetch_add(1, Ordering::Relaxed);
            if let Some(t) = self.prepni.lock().unwrap().take() {
                self.ta = t + 20;
                self.zvuk *= self.nasobok;
            }
            if self.chyba_po.is_some_and(|c| n >= c) {
                return Err(Chyba::PoskodeneData("skúšobná chyba".into()));
            }
            if self.tv > 60_000 {
                return Ok(None);
            }
            let (stopa, t, velkost) = if self.ta <= self.tv {
                self.ta += 20;
                (1, self.ta - 20, self.zvuk)
            } else {
                self.tv += 40;
                (0, self.tv - 40, self.obraz)
            };
            Ok(Some(Paket { stopa, data: vec![0; velkost], pts: Some(t), klucovy: true, ..Paket::default() }))
        }
        fn posun(&mut self, ciel_ns: i64, _: Posun) -> Vysledok<i64> {
            Ok(ciel_ns)
        }
    }

    fn dva_prudy(chyba_po: Option<usize>) -> (DvaPrudy, Arc<Mutex<Option<i64>>>, Arc<AtomicUsize>) {
        let z = Zlomok::novy(1, 1000).unwrap();
        let prepni = Arc::new(Mutex::new(None));
        let citani = Arc::new(AtomicUsize::new(0));
        let k = DvaPrudy {
            stopy: vec![Stopa::nova(1, Kodek::H264, z), Stopa::nova(2, Kodek::Aac, z)],
            tv: 0,
            ta: 0,
            obraz: 2000,
            zvuk: 32,
            nasobok: 5,
            prepni: prepni.clone(),
            citani: citani.clone(),
            chyba_po,
        };
        (k, prepni, citani)
    }

    /// Čaká, kým vlákno prestane čítať (počet čítaní sa 50 ms nemení).
    fn pokoj(citani: &AtomicUsize) {
        let zaciatok = Instant::now();
        loop {
            let c = citani.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(50));
            if citani.load(Ordering::Relaxed) == c {
                return;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20), "vlákno neprestáva čítať");
        }
    }

    /// **H456 (posudok Fable N2):** plná fronta, prepnutie na zvuk s 5× vyšším tokom (AAC → E-AC-3). Predtým sa
    /// fronta po niekoľkých paketoch nového zvuku znova nasýtila – nový zvuk bol len na začiatku fronty a obraz za
    /// ním (asi 4/5 fronty) by hral bez zvuku, kým fronta neklesne pod 3/4. Teraz nový zvuk dobehne koniec fronty
    /// (pamäť najviac rozpočet + štvrtina) a pri prehrávaní nemá medzeru.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h456_prepnutie_na_vyssi_tok_pri_plnej_fronte_bez_medzery() {
        const ROZPOCET: usize = 200_000;
        let (k, prepni, citani) = dva_prudy(None);
        let kv = Otvaranie::spusti(
            move || Ok(Box::new(k) as Box<dyn Kontajner>),
            VolbyVlakna { najviac_bajtov: ROZPOCET, ..VolbyVlakna::default() },
        )
        .unwrap();
        let mut kv = kv.cakaj(Duration::from_secs(10)).unwrap();
        pokoj(&citani);
        assert!(kv.stav_fronty().bajtov >= ROZPOCET, "{:?}", kv.stav_fronty());
        let mut zvuk_naposledy = 0;
        for _ in 0..20 {
            let p = kv.dalsi_paket().unwrap().unwrap();
            if p.stopa == 1 {
                zvuk_naposledy = p.pts.unwrap();
            }
        }
        pokoj(&citani);
        let z = kv.zasah_fronty();
        let t = z.poloha(&[1]).unwrap();
        assert_eq!(t, zvuk_naposledy * 1_000_000);
        *prepni.lock().unwrap() = Some(zvuk_naposledy);
        z.vymen_stopy(&[1]);
        pokoj(&citani);
        {
            let st = kv.sp.zamkni();
            let najviac =
                |s: usize| st.fronta.iter().filter(|p| p.stopa == s).filter_map(|p| p.pts).max().unwrap();
            assert!(
                najviac(1) >= najviac(0) - 40,
                "nový zvuk do {} ms, obraz do {} ms",
                najviac(1),
                najviac(0)
            );
            assert!(st.bajtov <= ROZPOCET + ROZPOCET / 4 + 2000, "pamäť {} B", st.bajtov);
            assert!(st.nasytene && st.podla_casu.is_empty());
        }
        // prehrávanie do 20 s: zvuk bez medzery a nikdy za obrazom
        let mut a = zvuk_naposledy;
        let zaciatok = Instant::now();
        loop {
            match kv.dalsi_paket().unwrap() {
                Some(p) if p.stopa == 1 => {
                    assert_eq!(p.pts.unwrap(), a + 20, "medzera v zvuku");
                    a += 20;
                    assert_eq!(p.data.len(), 160, "nový zvuk");
                }
                Some(p) => {
                    let v = p.pts.unwrap();
                    assert!(a >= v - 100, "obraz {v} ms bez zvuku (zvuk do {a} ms)");
                    if v > 20_000 {
                        break;
                    }
                }
                None => {
                    assert!(zaciatok.elapsed() < Duration::from_secs(20), "vlákno sa zaseklo");
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        }
    }

    /// **H456 (posudok Fable N8):** chyba kontajnera sa ohlási raz – ani žiadosť o iný zvuk po nej (ďalšie volanie
    /// kontajnera, ktoré chybu zopakuje) ju neohlási znova.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h456_chyba_sa_ohlasi_raz() {
        let (k, _, citani) = dva_prudy(Some(30));
        let mut kv = spusti_dva(k);
        let mut chyb = 0;
        let mut paketov = 0;
        let zaciatok = Instant::now();
        loop {
            match kv.dalsi_paket() {
                Ok(Some(_)) => paketov += 1,
                Ok(None) if kv.caka_na_udaje() => {
                    assert!(zaciatok.elapsed() < Duration::from_secs(10), "vlákno sa zaseklo");
                    std::thread::sleep(Duration::from_micros(200));
                }
                Ok(None) => break,
                Err(_) => {
                    chyb += 1;
                    // žiadosť o iný zvuk po chybe – kontajner sa zavolá znova a chybu zopakuje
                    let c = citani.load(Ordering::Relaxed);
                    kv.zasah_fronty().zobud();
                    while citani.load(Ordering::Relaxed) == c {
                        assert!(zaciatok.elapsed() < Duration::from_secs(10), "žiadosť nezobudila vlákno");
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    pokoj(&citani);
                }
            }
        }
        assert_eq!((paketov, chyb), (30, 1));
        assert!(kv.stav_fronty().koniec);
    }

    /// H456: zásoba pre titulky – plná fronta áno, po vybratí pod rozpočet podľa predstihu, prečítaná do konca áno.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn h456_zasoba_pre_titulky() {
        let (k, _, citani) = dva_prudy(None);
        let kv = Otvaranie::spusti(
            move || Ok(Box::new(k) as Box<dyn Kontajner>),
            VolbyVlakna { najviac_bajtov: 200_000, ..VolbyVlakna::default() },
        )
        .unwrap()
        .cakaj(Duration::from_secs(10))
        .unwrap();
        pokoj(&citani);
        let z = kv.zasah_fronty();
        assert!(z.ma_zasobu(30_000_000_000), "plná fronta (asi 4 s) – vlákno spí");
        // fronta nie je plná (vlákno spí ďalej – bez budenia), predstih 3 s
        {
            let mut st = kv.sp.zamkni();
            st.nasytene = false;
            for s in 0..2 {
                st.vybraty_ns[s] = st.vlozeny_ns[s].map(|t| t - 3_000_000_000);
            }
        }
        assert!(z.ma_zasobu(2_000_000_000));
        assert!(!z.ma_zasobu(30_000_000_000));
        kv.sp.zamkni().koniec = true;
        assert!(z.ma_zasobu(30_000_000_000), "prečítané do konca");
    }

    fn spusti_dva(k: DvaPrudy) -> KontajnerVoVlakne {
        Otvaranie::spusti(move || Ok(Box::new(k) as Box<dyn Kontajner>), VolbyVlakna::default())
            .unwrap()
            .cakaj(Duration::from_secs(10))
            .unwrap()
    }
}
