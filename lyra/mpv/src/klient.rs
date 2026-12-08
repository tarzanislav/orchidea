//! **Klient (rukoväť `mpv_handle`)** – stav jednej rukoväte bezpečný pre vlákna: vlastnosti a voľby, front udalostí,
//! čakanie s časovým limitom, budenie aplikácie, odpovede na asynchrónne požiadavky, sledovanie vlastností,
//! háčiky (`on_load`, `on_unload`), záznamy a zoznam skladieb. Prehrávanie samo robí vlákno prehrávača
//! ([`crate::prehravac`]); klient mu posiela žiadosti a prehrávač mu vracia stav.
//!
//! Zmluva podľa client.h a inventára #23 (§7):
//! - každá asynchrónna požiadavka s návratom ≥ 0 dostane **presne jednu** odpoveď s tým istým `reply_userdata`,
//! - po `observe` vždy prvá (počiatočná) udalosť; zmeny sa zlučujú, kým je front neprázdny – udalosti
//!   o zmenách sa tvoria až pri čítaní z prázdneho frontu (ako mpv),
//! - spätné volanie budenia sa volá „hranou“ – raz, kým aplikácia nezavolá `mpv_wait_event`; po zrušení už nikdy,
//! - `mpv_wait_event(…, 0)` nikdy nečaká; záporný limit čaká, kým nepríde udalosť alebo `mpv_wakeup`.

use crate::hodnota::{Chyba, Format, Hodnota, cas_z_textu};
use crate::prehravac::{CielPosunu, Ziadost};
use crate::titulky::{ExternaStopa, VyberTitulkov, VystupTitulkov};
use crate::video::VystupVidea;
use crate::vlastnosti::{self, Druh};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Spätné volanie aplikácie (budenie, nová snímka) – obal vytvorí rozhranie C.
pub type Spatne = Box<dyn Fn() + Send + Sync>;

/// Zámok, ktorý prežije pád iného vlákna (otrávený zámok sa použije ďalej – stav je vždy konzistentný po krokoch).
pub(crate) fn zamkni<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Úroveň záznamu (`mpv_log_level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Uroven {
    Fatalna = 10,
    Chyba = 20,
    Varovanie = 30,
    Info = 40,
    Podrobne = 50,
    Ladenie = 60,
    Stopa = 70,
}

impl Uroven {
    pub fn meno(self) -> &'static str {
        match self {
            Uroven::Fatalna => "fatal",
            Uroven::Chyba => "error",
            Uroven::Varovanie => "warn",
            Uroven::Info => "info",
            Uroven::Podrobne => "v",
            Uroven::Ladenie => "debug",
            Uroven::Stopa => "trace",
        }
    }
}

/// Dôvod konca súboru (`mpv_end_file_reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DovodKonca {
    Koniec = 0,
    Zastavene = 2,
    Ukoncenie = 3,
    Chyba = 4,
}

/// Udalosť pre aplikáciu (`mpv_event` a jeho údaje).
#[derive(Debug, Clone, PartialEq)]
pub enum Udalost {
    Vypnutie,
    Zaznam { prefix: String, uroven: Uroven, text: String },
    OdpovedCitania { ud: u64, chyba: i32, meno: String, format: Format, hodnota: Option<Hodnota> },
    OdpovedZapisu { ud: u64, chyba: i32 },
    OdpovedPrikazu { ud: u64, chyba: i32, vysledok: Hodnota },
    ZaciatokSuboru { id: i64 },
    KoniecSuboru { dovod: DovodKonca, chyba: i32, id: i64 },
    SuborNacitany,
    Necinnost,
    SpravaKlienta { argumenty: Vec<String> },
    ZmenaVidea,
    ZmenaZvuku,
    Posun,
    ZaciatokPrehravania,
    ZmenaVlastnosti { ud: u64, meno: String, format: Format, hodnota: Option<Hodnota> },
    Hak { ud: u64, meno: String, id: u64 },
}

impl Udalost {
    /// Číslo udalosti (`mpv_event_id`).
    pub fn id(&self) -> i32 {
        match self {
            Udalost::Vypnutie => 1,
            Udalost::Zaznam { .. } => 2,
            Udalost::OdpovedCitania { .. } => 3,
            Udalost::OdpovedZapisu { .. } => 4,
            Udalost::OdpovedPrikazu { .. } => 5,
            Udalost::ZaciatokSuboru { .. } => 6,
            Udalost::KoniecSuboru { .. } => 7,
            Udalost::SuborNacitany => 8,
            Udalost::Necinnost => 11,
            Udalost::SpravaKlienta { .. } => 16,
            Udalost::ZmenaVidea => 17,
            Udalost::ZmenaZvuku => 18,
            Udalost::Posun => 20,
            Udalost::ZaciatokPrehravania => 21,
            Udalost::ZmenaVlastnosti { .. } => 22,
            Udalost::Hak { .. } => 25,
        }
    }

    /// Odpovede sa nikdy nezahodia ani nevypnú (`mpv_request_event`) – bez nich aplikácia čaká navždy.
    fn je_odpoved(&self) -> bool {
        matches!(
            self,
            Udalost::OdpovedCitania { .. } | Udalost::OdpovedZapisu { .. } | Udalost::OdpovedPrikazu { .. }
        )
    }
}

/// Meno udalosti (`mpv_event_name`).
pub fn meno_udalosti(id: i32) -> Option<&'static std::ffi::CStr> {
    Some(match id {
        0 => c"none",
        1 => c"shutdown",
        2 => c"log-message",
        3 => c"get-property-reply",
        4 => c"set-property-reply",
        5 => c"command-reply",
        6 => c"start-file",
        7 => c"end-file",
        8 => c"file-loaded",
        11 => c"idle",
        14 => c"tick",
        16 => c"client-message",
        17 => c"video-reconfig",
        18 => c"audio-reconfig",
        20 => c"seek",
        21 => c"playback-restart",
        22 => c"property-change",
        24 => c"queue-overflow",
        25 => c"hook",
        _ => return None,
    })
}

#[derive(Debug)]
struct Sledovanie {
    ud: u64,
    meno: String,
    format: Format,
    /// Posledná odoslaná hodnota (surová); `None` = ešte nič (počiatočná udalosť príde vždy).
    posledna: Option<Hodnota>,
    spinave: bool,
}

#[derive(Debug, Clone)]
struct Hak {
    ud: u64,
    meno: String,
    priorita: i32,
    poradie: u64,
}

/// Položka zoznamu skladieb.
#[derive(Debug, Clone, PartialEq)]
pub struct Polozka {
    pub id: i64,
    /// Adresa presne ako od aplikácie (`path` – media_kit podľa nej hľadá hlavičky HTTP).
    pub cesta: String,
    pub titul: Option<String>,
    /// Voľby len pre túto položku (`loadfile … start=10,…`).
    pub volby: Vec<(String, String)>,
}

/// Stav rukoväte pod jedným zámkom (krátke kritické úseky – nikto pod ním nečaká na prehrávač).
#[derive(Debug)]
pub(crate) struct Stav {
    pub(crate) hodnoty: HashMap<String, Hodnota>,
    fronta: VecDeque<Udalost>,
    sledovania: Vec<Sledovanie>,
    haky: Vec<Hak>,
    cakajuce_haky: HashSet<u64>,
    dalsi_hak: u64,
    pub(crate) zoznam: Vec<Polozka>,
    pub(crate) dalsie_id: i64,
    /// `playlist-pos` – aktuálna položka.
    pub(crate) pozicia: Option<usize>,
    /// Položka, ktorú práve prehráva prehrávač (`playlist-playing-pos`).
    pub(crate) hra: Option<i64>,
    /// Súbor je otvorený v prehrávači (posun, čas …).
    pub(crate) subor_otvoreny: bool,
    /// Poradie pred zamiešaním (`playlist-unshuffle`).
    pub(crate) pred_zamiesanim: Option<Vec<i64>>,
    uroven_zaznamu: Option<Uroven>,
    vypnute_udalosti: u64,
    prebudit: bool,
    pub(crate) inicializovany: bool,
    pub(crate) ukonceny: bool,
    /// Číslo poslednej žiadosti, ktorá mení súbor (načítanie, zastavenie) – staršie správy prehrávača sa ignorujú.
    pub(crate) generacia: u64,
    nezname: HashSet<String>,
    pub(crate) posli: Option<Sender<Ziadost>>,
    /// Stopy súboru od prehrávača (`track-list` bez externých titulkov).
    pub(crate) stopy_vnutorne: Vec<Hodnota>,
    /// Externé titulky (`sub-add`) – platia pre generáciu, v ktorej boli pridané.
    pub(crate) externe: Vec<ExternaStopa>,
    pub(crate) dalsi_kluc_titulkov: u64,
    /// Naposledy poslaný výber titulkov (generácia, hlavné, druhé) – posiela sa len zmena.
    titulky_poslane: Option<KlucVyberuTitulkov>,
    /// H98: `hwdec` nastavila aplikácia (predvolené `no` ako mpv sa neráta). H102: `hwdec=no` od aplikácie pustí
    /// softvér len na krabičke bez kodeku V4L2 (chladný systém – `prehravac::vyber_dekoder`).
    hwdec_aplikacie: bool,
}

/// Generácia súboru a kľúče hlavného a druhého výberu titulkov.
type KlucVyberuTitulkov = (u64, (u8, u64), (u8, u64));

/// Klient – jedna rukoväť `mpv_handle`.
pub struct Klient {
    pub(crate) stav: Mutex<Stav>,
    cv: Condvar,
    budenie: Mutex<(Option<Spatne>, bool)>,
    /// Snímky pre vykresľovanie a `video-out-params` (atomicky, bez zámku stavu – rastrovacie vlákno, §7 bod 10).
    pub(crate) video: Arc<VystupVidea>,
    /// Titulky na obrazovke pre vykresľovanie (obsah a voľby kreslenia – bez zámku stavu).
    pub(crate) titulky: Arc<VystupTitulkov>,
    vlakno: Mutex<Option<JoinHandle<()>>>,
    zaciatok: Instant,
}

impl std::fmt::Debug for Klient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Klient").finish_non_exhaustive()
    }
}

/// Najviac čakajúcich záznamov (ostatné udalosti sa nezahadzujú).
const NAJVIAC_ZAZNAMOV: usize = 1000;
/// Poistka háčika: aplikácia, ktorá háčik nedokončí, nezasekne prehrávač navždy (mpv čaká bez limitu).
const NAJDLHSI_HAK: Duration = Duration::from_secs(15);

/// Záznam na štandardný chybový výstup (`LYRA_MPV_ZAZNAM=1` – všetko, inak len chyby a varovania).
pub(crate) fn na_vystup(uroven: Uroven, prefix: &str, text: &str) {
    let vsetko = std::env::var_os("LYRA_MPV_ZAZNAM").is_some();
    if vsetko || uroven <= Uroven::Varovanie {
        eprintln!("[lyra-mpv] {} {prefix}: {}", uroven.meno(), text.trim_end());
    }
}

impl Klient {
    pub fn novy() -> Arc<Klient> {
        let mut hodnoty = HashMap::new();
        for (m, h) in vlastnosti::predvolene() {
            hodnoty.insert(m.to_string(), h);
        }
        // skúšky a CI: výber dekodéra premennou prostredia (inak voľba `lyra-dekoder`)
        if let Ok(d) = std::env::var("LYRA_MPV_DEKODER")
            && ["auto", "v4l2", "sw", "skuska", "prazdny"].contains(&d.as_str())
        {
            hodnoty.insert("lyra-dekoder".into(), Hodnota::Text(d));
        }
        Arc::new(Klient {
            stav: Mutex::new(Stav {
                hodnoty,
                fronta: VecDeque::new(),
                sledovania: Vec::new(),
                haky: Vec::new(),
                cakajuce_haky: HashSet::new(),
                dalsi_hak: 1,
                zoznam: Vec::new(),
                dalsie_id: 1,
                pozicia: None,
                hra: None,
                subor_otvoreny: false,
                pred_zamiesanim: None,
                uroven_zaznamu: None,
                vypnute_udalosti: 0,
                prebudit: false,
                inicializovany: false,
                ukonceny: false,
                generacia: 0,
                nezname: HashSet::new(),
                posli: None,
                stopy_vnutorne: Vec::new(),
                externe: Vec::new(),
                dalsi_kluc_titulkov: 1,
                titulky_poslane: None,
                hwdec_aplikacie: false,
            }),
            cv: Condvar::new(),
            budenie: Mutex::new((None, false)),
            video: Arc::new(VystupVidea::novy()),
            titulky: Arc::new(VystupTitulkov::novy()),
            vlakno: Mutex::new(None),
            zaciatok: Instant::now(),
        })
    }

    /// Monotónny čas rukoväte (`mpv_get_time_ns`).
    pub fn cas_ns(&self) -> i64 {
        self.zaciatok.elapsed().as_nanos().min(i64::MAX as u128) as i64 + 1_000_000_000
    }

    // ------------------------------------------------------------------------------------- životný cyklus

    /// `mpv_initialize` – spustí vlákno prehrávača.
    pub fn inicializuj(self: &Arc<Self>) -> Result<(), Chyba> {
        let mut s = zamkni(&self.stav);
        if s.inicializovany {
            return Err(Chyba::ZlyParameter);
        }
        if s.ukonceny {
            return Err(Chyba::Neinicializovane);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let vlakno = crate::prehravac::spusti(self.clone(), rx).map_err(|_| Chyba::Vseobecna)?;
        s.posli = Some(tx);
        s.inicializovany = true;
        drop(s);
        *zamkni(&self.vlakno) = Some(vlakno);
        Ok(())
    }

    /// `mpv_terminate_destroy` – zastaví prehrávač a počká na jeho vlákno.
    pub fn ukonci(&self) {
        let mut s = zamkni(&self.stav);
        s.ukonceny = true;
        s.generacia += 1;
        if let Some(p) = s.posli.take() {
            let _ = p.send(Ziadost::Koniec);
        }
        drop(s);
        self.cv.notify_all();
        if let Some(v) = zamkni(&self.vlakno).take()
            && v.thread().id() != std::thread::current().id()
        {
            let _ = v.join();
        }
        self.video.zrus_aktualizaciu();
        self.nastav_budenie(None);
    }

    // ------------------------------------------------------------------------------------- budenie a udalosti

    /// `mpv_set_wakeup_callback` – mpv ho hneď raz zavolá; po zrušení (None) sa už nikdy nezavolá (volá sa pod
    /// zámkom budenia).
    pub fn nastav_budenie(&self, cb: Option<Spatne>) {
        let mut b = zamkni(&self.budenie);
        b.1 = cb.is_some();
        b.0 = cb;
        if let Some(f) = b.0.as_ref() {
            f();
        }
    }

    /// Prebudí aplikáciu: čakajúce `mpv_wait_event` a spätné volanie (raz do ďalšieho `mpv_wait_event`).
    fn zobud_aplikaciu(&self) {
        self.cv.notify_all();
        let mut b = zamkni(&self.budenie);
        if !b.1 {
            b.1 = true;
            if let Some(f) = b.0.as_ref() {
                f();
            }
        }
    }

    /// `mpv_wakeup` – čakajúce `mpv_wait_event` vráti `MPV_EVENT_NONE`.
    pub fn prebud(&self) {
        zamkni(&self.stav).prebudit = true;
        self.zobud_aplikaciu();
    }

    fn pridaj(&self, s: &mut Stav, u: Udalost) {
        if !u.je_odpoved() && s.vypnute_udalosti & (1u64 << (u.id() as u64 & 63)) != 0 {
            return;
        }
        if matches!(u, Udalost::Zaznam { .. })
            && s.fronta.iter().filter(|x| matches!(x, Udalost::Zaznam { .. })).count() >= NAJVIAC_ZAZNAMOV
        {
            return;
        }
        s.fronta.push_back(u);
    }

    /// Pridá udalosť a prebudí aplikáciu (volá prehrávač).
    pub(crate) fn udalost(&self, u: Udalost) {
        let mut s = zamkni(&self.stav);
        self.pridaj(&mut s, u);
        drop(s);
        self.zobud_aplikaciu();
    }

    /// `mpv_wait_event` – `cakanie_s` 0 = nečakať, záporné = bez limitu. `None` = `MPV_EVENT_NONE`.
    pub fn cakaj(&self, cakanie_s: f64) -> Option<Udalost> {
        // hrana budenia sa vynuluje pred čítaním – udalosť pridaná potom zobudí znova (nič sa nestratí)
        zamkni(&self.budenie).1 = false;
        let koniec =
            (cakanie_s > 0.0).then(|| Instant::now() + Duration::from_secs_f64(cakanie_s.min(1.0e6)));
        let mut s = zamkni(&self.stav);
        loop {
            if s.fronta.is_empty() {
                vytvor_zmeny(&mut s);
            }
            if let Some(u) = s.fronta.pop_front() {
                return Some(u);
            }
            if s.prebudit {
                s.prebudit = false;
                return None;
            }
            if cakanie_s.is_nan() || cakanie_s == 0.0 {
                return None;
            }
            match koniec {
                None => s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner()),
                Some(k) => {
                    let zvysok = k.saturating_duration_since(Instant::now());
                    if zvysok.is_zero() {
                        return None;
                    }
                    s = self.cv.wait_timeout(s, zvysok).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
        }
    }

    /// `mpv_request_event`.
    pub fn ziadaj_udalost(&self, id: i32, zapni: bool) -> Result<(), Chyba> {
        if meno_udalosti(id).is_none() || id == 0 {
            return Err(Chyba::ZlyParameter);
        }
        let mut s = zamkni(&self.stav);
        let bit = 1u64 << id;
        if zapni {
            s.vypnute_udalosti &= !bit;
        } else {
            s.vypnute_udalosti |= bit;
        }
        Ok(())
    }

    /// `mpv_request_log_messages` – „no“ vypne; inak najmenej závažná úroveň, ktorá sa ešte pošle.
    pub fn ziadaj_zaznamy(&self, uroven: &str) -> Result<(), Chyba> {
        let u = match uroven {
            "no" => None,
            "fatal" => Some(Uroven::Fatalna),
            "error" => Some(Uroven::Chyba),
            "warn" => Some(Uroven::Varovanie),
            "info" | "status" | "terminal-default" => Some(Uroven::Info),
            "v" => Some(Uroven::Podrobne),
            "debug" => Some(Uroven::Ladenie),
            "trace" => Some(Uroven::Stopa),
            _ => return Err(Chyba::ZlyParameter),
        };
        zamkni(&self.stav).uroven_zaznamu = u;
        Ok(())
    }

    /// Záznam pre aplikáciu (`MPV_EVENT_LOG_MESSAGE`). media_kit ukáže chyby s prefixom `file`, `vd`, `ad`,
    /// `cplayer`, `stream` (inventár §7 bod 16).
    pub(crate) fn zaznam(&self, uroven: Uroven, prefix: &str, text: &str) {
        na_vystup(uroven, prefix, text);
        let mut s = zamkni(&self.stav);
        if s.uroven_zaznamu.is_some_and(|u| uroven <= u) {
            let mut t = text.to_string();
            if !t.ends_with('\n') {
                t.push('\n');
            }
            self.pridaj(&mut s, Udalost::Zaznam { prefix: prefix.into(), uroven, text: t });
            drop(s);
            self.zobud_aplikaciu();
        }
    }

    /// Záznam, ktorý ide na štandardný chybový výstup vždy (aj bez `LYRA_MPV_ZAZNAM`): výber výstupu zvuku – hybrid
    /// (F) kopíruje výstup aplikácie do záznamu krabičky, takže riadok „ao: zvuk: …“ ukáže, čo sa na nej stalo.
    pub(crate) fn zaznam_vzdy(&self, uroven: Uroven, prefix: &str, text: &str) {
        if std::env::var_os("LYRA_MPV_ZAZNAM").is_none() && uroven > Uroven::Varovanie {
            eprintln!("[lyra-mpv] {} {prefix}: {}", uroven.meno(), text.trim_end());
        }
        self.zaznam(uroven, prefix, text);
    }

    pub(crate) fn nezname_meno(&self, s: &mut Stav, druh: &str, meno: &str) {
        if s.nezname.len() < 512 && s.nezname.insert(format!("{druh}:{meno}")) {
            na_vystup(Uroven::Varovanie, "lyra", &format!("neznáme meno ({druh}): {meno}"));
        }
    }

    // ------------------------------------------------------------------------------------- vlastnosti

    /// Zmeny od prehrávača: uloží hodnoty, označí sledovania a prebudí aplikáciu, ak sa niečo zmenilo.
    pub(crate) fn aktualizuj(&self, zmeny: Vec<(&str, Hodnota)>) {
        let mut s = zamkni(&self.stav);
        let mut zmena = false;
        for (m, h) in zmeny {
            if m == "track-list" {
                // stopy súboru – spoja sa s externými titulkami a vyberie sa stopa titulkov (sid)
                s.stopy_vnutorne = match h {
                    Hodnota::Pole(p) => p,
                    _ => Vec::new(),
                };
                zmena |= obnov_stopy(&mut s);
                continue;
            }
            zmena |= uloz(&mut s, m, h);
        }
        drop(s);
        if zmena {
            self.zobud_aplikaciu();
        }
    }

    /// Hodnota zo stavu (pre prehrávač).
    pub(crate) fn hodnota(&self, meno: &str) -> Hodnota {
        zamkni(&self.stav).hodnoty.get(meno).cloned().unwrap_or(Hodnota::Nic)
    }

    /// H98: `hwdec`, ak ju nastavila aplikácia (predvolená `no` sa neráta – výber dekodéra ostáva `auto`).
    pub(crate) fn hwdec_aplikacie(&self) -> Option<String> {
        let s = zamkni(&self.stav);
        if !s.hwdec_aplikacie {
            return None;
        }
        s.hodnoty.get("hwdec").and_then(Hodnota::ako_text).map(String::from)
    }

    /// `mpv_get_property` – surová hodnota (uzol). `video-out-params` sa číta bez zámku stavu (atomicky).
    pub fn citaj(&self, meno: &str) -> Result<Hodnota, Chyba> {
        let meno = meno.strip_prefix("options/").unwrap_or(meno);
        if meno == "video-out-params" {
            return self.video.parametre_vystupu().ok_or(Chyba::VlastnostNedostupna);
        }
        let mut s = zamkni(&self.stav);
        match s.hodnoty.get(meno) {
            Some(Hodnota::Nic) => Err(Chyba::VlastnostNedostupna),
            Some(h) => Ok(h.clone()),
            None => {
                if let Some(h) = citaj_podvlastnost(&s, meno) {
                    return h;
                }
                self.nezname_meno(&mut s, "čítanie", meno);
                Err(Chyba::VlastnostNenajdena)
            }
        }
    }

    /// Čítanie v žiadanom formáte (STRING, FLAG, INT64, DOUBLE, NODE, OSD_STRING).
    pub fn citaj_vo_formate(&self, meno: &str, f: Format) -> Result<Hodnota, Chyba> {
        let h = self.citaj(meno)?;
        if f == Format::OsdText {
            return h.na_osd(meno).map(Hodnota::Text).ok_or(Chyba::VlastnostNedostupna);
        }
        h.do_formatu(f)
    }

    /// `mpv_set_property` / `mpv_set_option` – zápis s prevodom podľa typu vlastnosti.
    pub fn nastav(&self, meno: &str, h: Hodnota) -> Result<(), Chyba> {
        let meno = meno.strip_prefix("options/").unwrap_or(meno);
        let mut s = zamkni(&self.stav);
        let r = self.nastav_v(&mut s, meno, h);
        drop(s);
        self.zobud_aplikaciu();
        r
    }

    fn nastav_v(&self, s: &mut Stav, meno: &str, h: Hodnota) -> Result<(), Chyba> {
        let Some(p) = vlastnosti::popis(meno) else {
            if meno.is_empty() || meno.len() > 256 {
                return Err(Chyba::VlastnostNenajdena);
            }
            // únikové rozhranie aplikácie (§3.7): uložiť a zapísať meno – jedno spustenie ukáže skutočnú množinu
            self.nezname_meno(s, "zápis", meno);
            uloz(s, meno, h);
            return Ok(());
        };
        if p.druh == Druh::Citanie {
            return Err(Chyba::VlastnostNedostupna);
        }
        let h = h.podla_typu(p.typ)?;
        match (p.druh, meno) {
            (Druh::Volba, "volume") => {
                let max = s.hodnoty.get("volume-max").and_then(Hodnota::ako_desatinne).unwrap_or(130.0);
                let x = h.ako_desatinne().unwrap_or(100.0);
                if !(0.0..=max).contains(&x) {
                    return Err(Chyba::ChybaVlastnosti);
                }
                uloz(s, meno, Hodnota::Desatinne(x));
            }
            (Druh::Volba, "loop") => {
                uloz(s, "loop-playlist", h);
            }
            (Druh::Volba, "sub-visibility" | "sub-scale" | "sub-pos") => {
                uloz(s, meno, h);
                self.volby_titulkov(s);
            }
            (Druh::Volba, "hwdec") => {
                uloz(s, meno, h);
                s.hwdec_aplikacie = true;
            }
            (Druh::Volba, "sub-delay") => {
                if uloz(s, meno, h) {
                    posli(s, Ziadost::ObnovTitulky);
                }
            }
            (Druh::Volba, _) => {
                uloz(s, meno, h);
            }
            (_, "pause") => {
                let b = h.ako_priznak().unwrap_or(false);
                uloz(s, "pause", Hodnota::Priznak(b));
                posli(s, Ziadost::Pauza(b));
            }
            (_, "time-pos" | "percent-pos") => {
                if !s.subor_otvoreny {
                    return Err(Chyba::VlastnostNedostupna);
                }
                let x = h.ako_desatinne().ok_or(Chyba::FormatVlastnosti)?;
                let ciel = if meno == "time-pos" { CielPosunu::Cas(x) } else { CielPosunu::Percenta(x) };
                posli(s, Ziadost::Posun { ciel, presny: presny_posun(s, None) });
            }
            (_, "playlist-pos") => {
                let i = h.ako_cislo().ok_or(Chyba::FormatVlastnosti)?;
                if i < 0 {
                    self.zastav(s, true);
                } else if (i as usize) < s.zoznam.len() {
                    self.spusti(s, i as usize);
                } else {
                    return Err(Chyba::ChybaVlastnosti);
                }
            }
            (_, "speed") => {
                let x = h.ako_desatinne().unwrap_or(1.0);
                if !(0.01..=100.0).contains(&x) {
                    return Err(Chyba::ChybaVlastnosti);
                }
                uloz(s, "speed", Hodnota::Desatinne(x));
                posli(s, Ziadost::Rychlost(x));
            }
            (_, "vid" | "video") => {
                let zmena = uloz(s, "vid", h);
                if zmena && s.subor_otvoreny {
                    posli(s, Ziadost::ZmenaStopy);
                }
            }
            (_, "aid" | "audio") => {
                uloz(s, "aid", h);
            }
            (_, "sid" | "sub") => {
                uloz(s, "sid", h);
                obnov_stopy(s);
            }
            (_, "secondary-sid") => {
                uloz(s, "secondary-sid", h);
                obnov_stopy(s);
            }
            (_, m) => {
                uloz(s, m, h);
            }
        }
        Ok(())
    }

    /// `mpv_del_property` – voľba sa vráti na predvolenú hodnotu (neznáma sa zmaže).
    pub fn zmaz(&self, meno: &str) -> Result<(), Chyba> {
        let mut s = zamkni(&self.stav);
        let predvolena = vlastnosti::predvolene().into_iter().find(|(m, _)| *m == meno).map(|(_, h)| h);
        match (vlastnosti::popis(meno), predvolena) {
            (Some(p), _) if p.druh == Druh::Citanie => Err(Chyba::VlastnostNedostupna),
            (Some(_), Some(h)) => {
                uloz(&mut s, meno, h);
                if meno == "hwdec" {
                    s.hwdec_aplikacie = false;
                }
                Ok(())
            }
            (Some(_), None) => Err(Chyba::Nepodporovane),
            (None, _) => match s.hodnoty.remove(meno) {
                Some(_) => Ok(()),
                None => Err(Chyba::VlastnostNenajdena),
            },
        }
    }

    // ------------------------------------------------------------------------------------- asynchrónne

    /// `mpv_set_property_async` – zápis hneď, odpoveď do frontu (presne jedna).
    pub fn nastav_async(&self, ud: u64, meno: &str, h: Hodnota) {
        let chyba = self.nastav(meno, h).err().map_or(0, Chyba::kod);
        self.udalost(Udalost::OdpovedZapisu { ud, chyba });
    }

    /// `mpv_get_property_async`.
    pub fn citaj_async(&self, ud: u64, meno: &str, f: Format) {
        let (chyba, hodnota) = match self.citaj_vo_formate(meno, f) {
            Ok(h) => (0, Some(h)),
            Err(e) => (e.kod(), None),
        };
        let format = if hodnota.is_some() { f } else { Format::Nic };
        self.udalost(Udalost::OdpovedCitania { ud, chyba, meno: meno.into(), format, hodnota });
    }

    /// `mpv_command_async` – príkaz sa vykoná hneď (krátky), odpoveď do frontu. Výnimka: `sub-add`/`sub-reload`
    /// zo siete (`http(s)://`) sťahuje vlastné vlákno – aplikácia na sieť nečaká.
    pub fn prikaz_async(self: &Arc<Self>, ud: u64, argumenty: Vec<String>) {
        if crate::prikazy::je_sietovy_prikaz_titulkov(&argumenty) {
            let k = self.clone();
            let a = argumenty.clone();
            let vlakno = std::thread::Builder::new().name("lyra-titulky".into()).spawn(move || {
                let (chyba, vysledok) = match k.prikaz(a) {
                    Ok(v) => (0, v),
                    Err(e) => (e.kod(), Hodnota::Nic),
                };
                k.udalost(Udalost::OdpovedPrikazu { ud, chyba, vysledok });
            });
            if vlakno.is_ok() {
                return;
            }
        }
        let (chyba, vysledok) = match self.prikaz(argumenty) {
            Ok(v) => (0, v),
            Err(e) => (e.kod(), Hodnota::Nic),
        };
        self.udalost(Udalost::OdpovedPrikazu { ud, chyba, vysledok });
    }

    // ------------------------------------------------------------------------------------- sledovanie

    /// `mpv_observe_property` – počiatočná udalosť príde vždy (aj pre neznáme meno – s formátom NONE).
    pub fn sleduj(&self, ud: u64, meno: &str, format: Format) -> Result<(), Chyba> {
        if matches!(format, Format::OsdText | Format::PoleUzlov | Format::MapaUzlov | Format::Bajty) {
            return Err(Chyba::FormatVlastnosti);
        }
        let mut s = zamkni(&self.stav);
        let meno = meno.strip_prefix("options/").unwrap_or(meno).to_string();
        if vlastnosti::popis(&meno).is_none() && !s.hodnoty.contains_key(&meno) {
            self.nezname_meno(&mut s, "sledovanie", &meno);
        }
        s.sledovania.push(Sledovanie { ud, meno, format, posledna: None, spinave: true });
        drop(s);
        self.zobud_aplikaciu();
        Ok(())
    }

    /// `mpv_unobserve_property` – počet zrušených sledovaní.
    pub fn nesleduj(&self, ud: u64) -> i32 {
        let mut s = zamkni(&self.stav);
        let pred = s.sledovania.len();
        s.sledovania.retain(|x| x.ud != ud);
        (pred - s.sledovania.len()) as i32
    }

    // ------------------------------------------------------------------------------------- háčiky

    /// `mpv_hook_add`.
    pub fn pridaj_hak(&self, ud: u64, meno: &str, priorita: i32) -> Result<(), Chyba> {
        let mut s = zamkni(&self.stav);
        let poradie = s.haky.len() as u64;
        s.haky.push(Hak { ud, meno: meno.into(), priorita, poradie });
        Ok(())
    }

    /// `mpv_hook_continue`.
    pub fn pokracuj_hak(&self, id: u64) -> Result<(), Chyba> {
        let mut s = zamkni(&self.stav);
        let bol = s.cakajuce_haky.remove(&id);
        drop(s);
        self.cv.notify_all();
        if bol { Ok(()) } else { Err(Chyba::ZlyParameter) }
    }

    /// Spustí háčiky `meno` (prehrávač čaká): pre každý udalosť `MPV_EVENT_HOOK` a čakanie na `mpv_hook_continue`
    /// (vyššia priorita skôr). Čakanie preruší ukončenie, poistka 15 s a pri `Some(generácia)` aj novšia žiadosť
    /// (`on_load` – načítanie sa ruší; `on_unload` sa dokončí vždy, aplikácia v ňom vracia voľby).
    pub(crate) fn spusti_haky(&self, meno: &str, generacia: Option<u64>) {
        let mut s = zamkni(&self.stav);
        let mut haky: Vec<Hak> = s.haky.iter().filter(|h| h.meno == meno).cloned().collect();
        haky.sort_by_key(|h| (std::cmp::Reverse(h.priorita), h.poradie));
        for h in haky {
            let id = s.dalsi_hak;
            s.dalsi_hak += 1;
            s.cakajuce_haky.insert(id);
            self.pridaj(&mut s, Udalost::Hak { ud: h.ud, meno: h.meno.clone(), id });
            drop(s);
            self.zobud_aplikaciu();
            let koniec = Instant::now() + NAJDLHSI_HAK;
            s = zamkni(&self.stav);
            let zrusene = |s: &Stav| s.ukonceny || generacia.is_some_and(|g| g != s.generacia);
            while s.cakajuce_haky.contains(&id) && !zrusene(&s) {
                let zvysok = koniec.saturating_duration_since(Instant::now());
                if zvysok.is_zero() {
                    s.cakajuce_haky.remove(&id);
                    drop(s);
                    self.zaznam(Uroven::Varovanie, "cplayer", &format!("háčik {meno} nedokončený do 15 s"));
                    s = zamkni(&self.stav);
                    break;
                }
                s = self.cv.wait_timeout(s, zvysok).unwrap_or_else(|e| e.into_inner()).0;
            }
            if zrusene(&s) {
                s.cakajuce_haky.remove(&id);
                return;
            }
        }
    }

    // ------------------------------------------------------------------------------------- zoznam skladieb

    /// Spustí položku `i` zoznamu (zápis `playlist-pos`, `loadfile … replace` …).
    pub(crate) fn spusti(&self, s: &mut Stav, i: usize) {
        let Some(p) = s.zoznam.get(i).cloned() else { return };
        s.generacia += 1;
        s.stopy_vnutorne.clear();
        s.pozicia = Some(i);
        s.hra = Some(p.id);
        let generacia = s.generacia;
        obnov_zoznam(s);
        posli(s, Ziadost::Nahraj { generacia, id: p.id, cesta: p.cesta, volby: p.volby });
    }

    /// Zastaví prehrávanie (`stop`, `playlist-play-index none`, `playlist-pos = -1`).
    pub(crate) fn zastav(&self, s: &mut Stav, ponechaj_zoznam: bool) {
        s.generacia += 1;
        s.stopy_vnutorne.clear();
        s.pozicia = None;
        s.hra = None;
        if !ponechaj_zoznam {
            s.zoznam.clear();
            s.pred_zamiesanim = None;
        }
        obnov_zoznam(s);
        let generacia = s.generacia;
        posli(s, Ziadost::Zastav { generacia });
    }

    /// Prehrávač začal súbor.
    pub(crate) fn zacal_subor(&self, generacia: u64, id: i64) {
        let mut s = zamkni(&self.stav);
        if generacia == s.generacia {
            s.subor_otvoreny = true;
            uloz(&mut s, "idle-active", Hodnota::Priznak(false));
            uloz(&mut s, "eof-reached", Hodnota::Priznak(false));
        }
        self.pridaj(&mut s, Udalost::ZaciatokSuboru { id });
        drop(s);
        self.zobud_aplikaciu();
    }

    /// Prehrávač je na konci súboru: `true` = zostať na poslednej snímke v pauze (`keep-open`), inak skončiť.
    pub(crate) fn drzat_na_konci(&self, generacia: u64) -> bool {
        let s = zamkni(&self.stav);
        if generacia != s.generacia {
            return false;
        }
        let keep =
            s.hodnoty.get("keep-open").and_then(|h| h.ako_text().map(String::from)).unwrap_or_default();
        let opakuj =
            |m: &str| s.hodnoty.get(m).and_then(Hodnota::ako_text).is_some_and(|t| !matches!(t, "no" | "0"));
        let dalsia = s.pozicia.is_some_and(|i| i + 1 < s.zoznam.len());
        match keep.as_str() {
            "always" => true,
            "yes" => !dalsia && !opakuj("loop-playlist") && !opakuj("loop-file"),
            _ => false,
        }
    }

    /// Prehrávač skončil súbor (koniec, zastavenie, chyba) – udalosť `END_FILE` a ďalšia položka alebo nečinnosť.
    pub(crate) fn skoncil_subor(&self, generacia: u64, id: i64, dovod: DovodKonca, chyba: i32) {
        let mut s = zamkni(&self.stav);
        self.pridaj(&mut s, Udalost::KoniecSuboru { dovod, chyba, id });
        if generacia == s.generacia {
            s.subor_otvoreny = false;
            let opakuj = |s: &Stav, m: &str| {
                s.hodnoty.get(m).and_then(Hodnota::ako_text).is_some_and(|t| !matches!(t, "no" | "0"))
            };
            let dalsia = match (dovod, s.pozicia) {
                (DovodKonca::Koniec, Some(i)) if opakuj(&s, "loop-file") => Some(i),
                (DovodKonca::Koniec | DovodKonca::Chyba, Some(i)) if i + 1 < s.zoznam.len() => Some(i + 1),
                (DovodKonca::Koniec, Some(_)) if opakuj(&s, "loop-playlist") && !s.zoznam.is_empty() => {
                    Some(0)
                }
                _ => None,
            };
            match dalsia {
                Some(i) => self.spusti(&mut s, i),
                None => {
                    s.pozicia = None;
                    s.hra = None;
                    obnov_zoznam(&mut s);
                    nastav_necinnost(&mut s);
                    self.pridaj(&mut s, Udalost::Necinnost);
                }
            }
        }
        drop(s);
        self.zobud_aplikaciu();
    }

    /// Prehrávač vybavil zastavenie (bez súboru) – nečinnosť, ak medzitým nepríšla novšia žiadosť.
    pub(crate) fn necinny(&self, generacia: u64) {
        let mut s = zamkni(&self.stav);
        if generacia == s.generacia {
            s.subor_otvoreny = false;
            let bol = s.hodnoty.get("idle-active") == Some(&Hodnota::Priznak(true));
            nastav_necinnost(&mut s);
            if !bol {
                self.pridaj(&mut s, Udalost::Necinnost);
            }
        }
        drop(s);
        self.zobud_aplikaciu();
    }

    /// Je táto generácia ešte aktuálna (prehrávač ruší načítanie, keď medzitým prišla novšia žiadosť)?
    pub(crate) fn aktualna(&self, generacia: u64) -> bool {
        let s = zamkni(&self.stav);
        s.generacia == generacia && !s.ukonceny
    }

    pub(crate) fn pridaj_v(&self, s: &mut Stav, u: Udalost) {
        self.pridaj(s, u);
    }

    pub(crate) fn nastav_vnutri(&self, s: &mut Stav, meno: &str, h: Hodnota) -> Result<(), Chyba> {
        self.nastav_v(s, meno, h)
    }

    pub(crate) fn zobud(&self) {
        self.zobud_aplikaciu();
    }

    /// Voľby kreslenia titulkov do schránky (`sub-visibility`, `sub-scale`, `sub-pos`); pri zmene prekreslenie.
    fn volby_titulkov(&self, s: &Stav) {
        let d = |m: &str, p: f64| s.hodnoty.get(m).and_then(Hodnota::ako_desatinne).unwrap_or(p);
        let v = crate::titulky::Volby {
            viditelne: s.hodnoty.get("sub-visibility").and_then(Hodnota::ako_priznak).unwrap_or(true),
            mierka: d("sub-scale", 1.0),
            poloha: d("sub-pos", 100.0),
        };
        if self.titulky.nastav_volby(v) {
            self.video.oznam();
        }
    }

    /// Prehrávač zmenil titulky na obrazovke – vlastnosti a prekreslenie.
    pub(crate) fn zmena_titulkov(
        &self,
        zmeny: Vec<(&str, Hodnota)>,
        obsah: Option<Option<crate::titulky::ObsahTitulkov>>,
    ) {
        if let Some(o) = obsah
            && self.titulky.zobraz(o)
        {
            self.video.oznam();
        }
        self.aktualizuj(zmeny);
    }
}

/// Typ, id a príznak výberu stopy v `track-list`.
fn typ_stopy(t: &Hodnota) -> Option<&str> {
    t.kluc("type").and_then(Hodnota::ako_text)
}

/// Rozhodne stopu titulkov podľa `sid`/`secondary-sid` (id, „auto“, „no“): index v zlúčenom zozname stôp.
/// „auto“ (len hlavné titulky): stopa s príznakom „default“ alebo „forced“, pri `subs-fallback=yes` (media_kit) aj
/// prvá stopa kontajnera; externé titulky sa samy nevyberajú (ako mpv – vyberie ich `sub-add … select`).
fn rozhodni_titulky(s: &Stav, zoznam: &[Hodnota], meno: &str) -> Option<usize> {
    let sub: Vec<usize> = (0..zoznam.len()).filter(|&i| typ_stopy(&zoznam[i]) == Some("sub")).collect();
    let priznak = |i: usize, k: &str| zoznam[i].kluc(k).and_then(Hodnota::ako_priznak).unwrap_or(false);
    match s.hodnoty.get(meno).and_then(Hodnota::na_text).as_deref() {
        None | Some("no") => None,
        Some("auto") if meno == "sid" => {
            let vnutorne: Vec<usize> = sub.iter().copied().filter(|&i| !priznak(i, "external")).collect();
            let fallback =
                s.hodnoty.get("subs-fallback").and_then(Hodnota::ako_text).is_some_and(|t| t == "yes");
            vnutorne
                .iter()
                .copied()
                .find(|&i| priznak(i, "forced") || priznak(i, "default"))
                .or(if fallback { vnutorne.first().copied() } else { None })
        }
        Some("auto") => None,
        Some(t) => {
            let id: i64 = t.trim().parse().ok()?;
            sub.into_iter().find(|&i| zoznam[i].kluc("id").and_then(Hodnota::ako_cislo) == Some(id))
        }
    }
}

/// Zlúči stopy súboru s externými titulkami (`track-list`, `current-tracks`), vyberie titulky podľa `sid` a
/// `secondary-sid` a pri zmene výberu ho pošle prehrávaču. Vráti, či sa niečo zmenilo.
pub(crate) fn obnov_stopy(s: &mut Stav) -> bool {
    let g = s.generacia;
    s.externe.retain(|e| e.generacia == g);
    let mut zoznam = s.stopy_vnutorne.clone();
    // id externých stôp ostávajú (sub-remove ich neposúva); zrážku so stopami kontajnera, ktoré prišli až po
    // sub-add, vyrieši prečíslovanie za ne
    let n_sub = zoznam.iter().filter(|t| typ_stopy(t) == Some("sub")).count() as i64;
    if s.externe.iter().any(|e| e.id <= n_sub) {
        for (i, e) in s.externe.iter_mut().enumerate() {
            e.id = n_sub + 1 + i as i64;
        }
    }
    for e in &s.externe {
        let mut m: Vec<(String, Hodnota)> = vec![
            ("id".into(), Hodnota::Cislo(e.id)),
            ("type".into(), Hodnota::text("sub")),
            ("src-id".into(), Hodnota::Cislo(0)),
            ("codec".into(), Hodnota::text(e.kodek)),
            ("default".into(), Hodnota::Priznak(false)),
            ("forced".into(), Hodnota::Priznak(false)),
            ("external".into(), Hodnota::Priznak(true)),
            ("external-filename".into(), Hodnota::text(e.url.clone())),
            ("selected".into(), Hodnota::Priznak(false)),
            ("image".into(), Hodnota::Priznak(false)),
            ("albumart".into(), Hodnota::Priznak(false)),
        ];
        m.push((
            "title".into(),
            Hodnota::text(e.titul.clone().unwrap_or_else(|| crate::titulky::meno_suboru(&e.url))),
        ));
        if let Some(j) = &e.jazyk {
            m.push(("lang".into(), Hodnota::text(j.clone())));
        }
        zoznam.push(Hodnota::Mapa(m));
    }
    let hlavne = rozhodni_titulky(s, &zoznam, "sid");
    let druhe = rozhodni_titulky(s, &zoznam, "secondary-sid").filter(|&i| Some(i) != hlavne);
    let n_vnutornych = s.stopy_vnutorne.len();
    let vyber = |i: Option<usize>| -> VyberTitulkov {
        match i {
            None => VyberTitulkov::Ziadne,
            Some(i) if i < n_vnutornych => match zoznam[i].kluc("ff-index").and_then(Hodnota::ako_cislo) {
                Some(f) if f >= 0 => VyberTitulkov::Vnutorna(f as usize),
                _ => VyberTitulkov::Ziadne,
            },
            Some(i) => {
                let e = &s.externe[i - n_vnutornych];
                VyberTitulkov::Externa { kluc: e.kluc, titulky: e.titulky.clone() }
            }
        }
    };
    let (vh, vd) = (vyber(hlavne), vyber(druhe));
    for (i, t) in zoznam.iter_mut().enumerate() {
        if typ_stopy(t) != Some("sub") {
            continue;
        }
        if let Hodnota::Mapa(m) = t {
            m.retain(|(k, _)| k != "selected" && k != "main-selection");
            let zvolena = Some(i) == hlavne || Some(i) == druhe;
            m.push(("selected".into(), Hodnota::Priznak(zvolena)));
            if zvolena {
                m.push(("main-selection".into(), Hodnota::Cislo(if Some(i) == hlavne { 0 } else { 1 })));
            }
        }
    }
    // current-tracks: zvolené stopy podľa druhu (video, audio, sub, sub2)
    let mut aktualne: Vec<(String, Hodnota)> = Vec::new();
    for t in &zoznam {
        let zvolena = t.kluc("selected").and_then(Hodnota::ako_priznak).unwrap_or(false);
        let kluc = match (typ_stopy(t), t.kluc("main-selection").and_then(Hodnota::ako_cislo)) {
            (Some("sub"), Some(1)) => "sub2",
            (Some(k), _) => k,
            _ => continue,
        };
        if zvolena && !aktualne.iter().any(|(k, _)| k == kluc) {
            aktualne.push((kluc.to_string(), t.clone()));
        }
    }
    let mut zmena = uloz(s, "track-list", Hodnota::Pole(zoznam));
    zmena |= uloz(s, "current-tracks", Hodnota::Mapa(aktualne));
    let kluc = (g, vh.kluc(), vd.kluc());
    if s.titulky_poslane != Some(kluc) {
        s.titulky_poslane = Some(kluc);
        posli(s, Ziadost::Titulky { generacia: g, hlavne: vh, druhe: vd });
    }
    zmena
}

/// Uloží hodnotu; pri zmene označí sledovania a dopočíta odvodené vlastnosti. Vráti, či sa niečo zmenilo.
pub(crate) fn uloz(s: &mut Stav, meno: &str, h: Hodnota) -> bool {
    if s.hodnoty.get(meno) == Some(&h) {
        return false;
    }
    s.hodnoty.insert(meno.to_string(), h);
    for x in s.sledovania.iter_mut().filter(|x| x.meno == meno) {
        x.spinave = true;
    }
    if matches!(meno, "time-pos" | "duration" | "speed") {
        let cas = s.hodnoty.get("time-pos").and_then(Hodnota::ako_desatinne);
        let trvanie = s.hodnoty.get("duration").and_then(Hodnota::ako_desatinne);
        let rychlost = s.hodnoty.get("speed").and_then(Hodnota::ako_desatinne).unwrap_or(1.0).max(0.01);
        let (pct, zvysok, hra) = match (cas, trvanie) {
            (Some(c), Some(d)) if d > 0.0 => (
                Hodnota::Desatinne((c / d * 100.0).clamp(0.0, 100.0)),
                Hodnota::Desatinne((d - c).max(0.0)),
                Hodnota::Desatinne((d - c).max(0.0) / rychlost),
            ),
            _ => (Hodnota::Nic, Hodnota::Nic, Hodnota::Nic),
        };
        for (m, v) in [("percent-pos", pct), ("time-remaining", zvysok), ("playtime-remaining", hra)] {
            if s.hodnoty.get(m) != Some(&v) {
                s.hodnoty.insert(m.into(), v);
                for x in s.sledovania.iter_mut().filter(|x| x.meno == m) {
                    x.spinave = true;
                }
            }
        }
    }
    true
}

pub(crate) fn posli(s: &mut Stav, z: Ziadost) {
    if let Some(p) = s.posli.as_ref() {
        let _ = p.send(z);
    }
}

/// Presný posun? Príznak príkazu (`exact`/`keyframes`), inak voľba `hr-seek` (media_kit: `yes`; predvolene mpv
/// presne len pri absolútnom posune – „default“).
pub(crate) fn presny_posun(s: &Stav, prikaz: Option<bool>) -> bool {
    if let Some(p) = prikaz {
        return p;
    }
    !matches!(s.hodnoty.get("hr-seek").and_then(Hodnota::ako_text), Some("no"))
}

fn nastav_necinnost(s: &mut Stav) {
    s.stopy_vnutorne.clear();
    s.externe.clear();
    for (m, h) in [
        ("idle-active", Hodnota::Priznak(true)),
        ("core-idle", Hodnota::Priznak(true)),
        ("eof-reached", Hodnota::Nic),
        ("time-pos", Hodnota::Nic),
        ("duration", Hodnota::Nic),
        ("path", Hodnota::Nic),
        ("filename", Hodnota::Nic),
        ("media-title", Hodnota::Nic),
        ("seekable", Hodnota::Nic),
        ("track-list", Hodnota::Pole(Vec::new())),
        ("current-tracks", Hodnota::Mapa(Vec::new())),
        ("video-params", Hodnota::Nic),
        ("audio-params", Hodnota::Nic),
        ("width", Hodnota::Nic),
        ("height", Hodnota::Nic),
        ("sub-text", Hodnota::Nic),
        ("secondary-sub-text", Hodnota::Nic),
        ("sub-start", Hodnota::Nic),
        ("sub-end", Hodnota::Nic),
        ("demuxer-cache-time", Hodnota::Nic),
        ("cache-buffering-state", Hodnota::Nic),
    ] {
        uloz(s, m, h);
    }
}

/// Vlastnosti `playlist`, `playlist-count`, `playlist-pos`, `playlist-playing-pos` zo zoznamu.
pub(crate) fn obnov_zoznam(s: &mut Stav) {
    let poz = s.pozicia;
    let hra = s.hra;
    let uzol = Hodnota::Pole(
        s.zoznam
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut m = vec![("filename".to_string(), Hodnota::Text(p.cesta.clone()))];
                if poz == Some(i) {
                    m.push(("current".into(), Hodnota::Priznak(true)));
                }
                if hra == Some(p.id) {
                    m.push(("playing".into(), Hodnota::Priznak(true)));
                }
                if let Some(t) = &p.titul {
                    m.push(("title".into(), Hodnota::Text(t.clone())));
                }
                m.push(("id".into(), Hodnota::Cislo(p.id)));
                Hodnota::Mapa(m)
            })
            .collect(),
    );
    let pocet = s.zoznam.len() as i64;
    let hraje = hra.and_then(|id| s.zoznam.iter().position(|p| p.id == id)).map_or(-1, |i| i as i64);
    uloz(s, "playlist", uzol);
    uloz(s, "playlist-count", Hodnota::Cislo(pocet));
    uloz(s, "playlist-pos", Hodnota::Cislo(poz.map_or(-1, |i| i as i64)));
    uloz(s, "playlist-playing-pos", Hodnota::Cislo(hraje));
}

/// Podvlastnosti ako `playlist/0/filename`, `track-list/count`, `metadata/by-key/title`.
fn citaj_podvlastnost(s: &Stav, meno: &str) -> Option<Result<Hodnota, Chyba>> {
    let (koren, zvysok) = meno.split_once('/')?;
    let mut h = s.hodnoty.get(koren)?.clone();
    for cast in zvysok.split('/') {
        h = match (&h, cast) {
            (Hodnota::Pole(p), "count") => Hodnota::Cislo(p.len() as i64),
            (Hodnota::Mapa(m), "list") => Hodnota::Pole(
                m.iter()
                    .map(|(k, v)| Hodnota::mapa([("key", Hodnota::text(k.clone())), ("value", v.clone())]))
                    .collect(),
            ),
            (Hodnota::Mapa(_), "by-key") => h.clone(),
            (Hodnota::Pole(p), i) => match i.parse::<usize>().ok().and_then(|i| p.get(i)) {
                Some(v) => v.clone(),
                None => return Some(Err(Chyba::VlastnostNedostupna)),
            },
            (Hodnota::Mapa(_), k) => match h.kluc(k) {
                Some(v) => v.clone(),
                None => return Some(Err(Chyba::VlastnostNedostupna)),
            },
            _ => return Some(Err(Chyba::VlastnostNenajdena)),
        };
    }
    Some(if h == Hodnota::Nic { Err(Chyba::VlastnostNedostupna) } else { Ok(h) })
}

/// Pri prázdnom fronte vytvorí udalosti `PROPERTY_CHANGE` pre zmenené sledované vlastnosti (zlučovanie zmien).
fn vytvor_zmeny(s: &mut Stav) {
    let mut nove = Vec::new();
    for x in s.sledovania.iter_mut().filter(|x| x.spinave) {
        x.spinave = false;
        let surova = s.hodnoty.get(&x.meno).cloned().unwrap_or(Hodnota::Nic);
        if x.posledna.as_ref() == Some(&surova) {
            continue;
        }
        let hodnota = match x.format {
            Format::Nic => None,
            f => surova.do_formatu(f).ok(),
        };
        let format = if hodnota.is_some() { x.format } else { Format::Nic };
        x.posledna = Some(surova);
        nove.push(Udalost::ZmenaVlastnosti { ud: x.ud, meno: x.meno.clone(), format, hodnota });
    }
    let vypnute = s.vypnute_udalosti & (1 << 22) != 0;
    if !vypnute {
        s.fronta.extend(nove);
    }
}

/// Cieľ príkazu `seek <cieľ> [príznaky]` (input.rst: relative, absolute, absolute-percent, relative-percent,
/// keyframes, exact; spájané „+“).
pub(crate) fn rozober_posun(ciel: &str, priznaky: &str) -> Result<(CielPosunu, Option<bool>), Chyba> {
    let x = cas_z_textu(ciel).ok_or(Chyba::Prikaz)?;
    let mut druh = "relative";
    let mut presny = None;
    for p in priznaky.split('+').filter(|p| !p.is_empty()) {
        match p {
            "relative" | "absolute" | "absolute-percent" | "relative-percent" => druh = p,
            "exact" => presny = Some(true),
            "keyframes" => presny = Some(false),
            _ => return Err(Chyba::Prikaz),
        }
    }
    let c = match druh {
        "absolute" => CielPosunu::Cas(x),
        "absolute-percent" => CielPosunu::Percenta(x),
        "relative-percent" => CielPosunu::RelativnePercenta(x),
        _ => CielPosunu::Relativne(x),
    };
    Ok((c, presny))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn prva_udalost_idle_active_ako_priznak_a_zlucovanie() {
        let k = Klient::novy();
        k.sleduj(7, "idle-active", Format::Priznak).unwrap();
        k.sleduj(8, "duration", Format::Desatinne).unwrap();
        k.sleduj(9, "neznama-vec", Format::Uzol).unwrap();
        let u = k.cakaj(0.0).unwrap();
        assert_eq!(
            u,
            Udalost::ZmenaVlastnosti {
                ud: 7,
                meno: "idle-active".into(),
                format: Format::Priznak,
                hodnota: Some(Hodnota::Priznak(true))
            }
        );
        // duration nie je dostupná – formát NONE, bez dát
        let u = k.cakaj(0.0).unwrap();
        assert!(matches!(u, Udalost::ZmenaVlastnosti { ud: 8, format: Format::Nic, hodnota: None, .. }));
        assert!(matches!(k.cakaj(0.0).unwrap(), Udalost::ZmenaVlastnosti { ud: 9, format: Format::Nic, .. }));
        assert_eq!(k.cakaj(0.0), None);
        // tri zmeny za sebou → jedna udalosť s poslednou hodnotou
        for d in [1.0, 2.0, 3.0] {
            k.aktualizuj(vec![("duration", Hodnota::Desatinne(d))]);
        }
        assert_eq!(
            k.cakaj(0.0),
            Some(Udalost::ZmenaVlastnosti {
                ud: 8,
                meno: "duration".into(),
                format: Format::Desatinne,
                hodnota: Some(Hodnota::Desatinne(3.0))
            })
        );
        assert_eq!(k.cakaj(0.0), None);
        assert_eq!(k.nesleduj(8), 1);
        k.aktualizuj(vec![("duration", Hodnota::Desatinne(4.0))]);
        assert_eq!(k.cakaj(0.0), None);
    }

    #[test]
    fn odpovede_presne_raz_a_budenie_hranou() {
        let k = Klient::novy();
        let pocet = Arc::new(AtomicUsize::new(0));
        let p = pocet.clone();
        k.nastav_budenie(Some(Box::new(move || {
            p.fetch_add(1, Ordering::SeqCst);
        })));
        // mpv volá budenie hneď pri nastavení
        assert_eq!(pocet.load(Ordering::SeqCst), 1);
        k.nastav_async(0, "pause", Hodnota::text("yes"));
        k.nastav_async(1, "neexistuje-xyz", Hodnota::text("1"));
        k.nastav_async(2, "volume", Hodnota::text("500"));
        k.nastav_async(3, "duration", Hodnota::Desatinne(1.0));
        // hrana: kým aplikácia nečíta, ďalšie budenie nepríde
        assert_eq!(pocet.load(Ordering::SeqCst), 1);
        let mut odpovede = Vec::new();
        while let Some(u) = k.cakaj(0.0) {
            if let Udalost::OdpovedZapisu { ud, chyba } = u {
                odpovede.push((ud, chyba));
            }
        }
        assert_eq!(
            odpovede,
            vec![(0, 0), (1, 0), (2, Chyba::ChybaVlastnosti.kod()), (3, Chyba::VlastnostNedostupna.kod())]
        );
        assert_eq!(k.citaj("pause"), Ok(Hodnota::Priznak(true)));
        k.nastav_async(4, "pause", Hodnota::Priznak(false));
        assert_eq!(pocet.load(Ordering::SeqCst), 2);
        k.nastav_budenie(None);
        k.nastav_async(5, "pause", Hodnota::Priznak(true));
        assert_eq!(pocet.load(Ordering::SeqCst), 2);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna")]
    fn cakanie_s_limitom_a_prebudenie() {
        let k = Klient::novy();
        let t = Instant::now();
        assert_eq!(k.cakaj(0.05), None);
        assert!(t.elapsed() >= Duration::from_millis(45));
        let k2 = k.clone();
        let v = std::thread::spawn(move || k2.cakaj(-1.0));
        std::thread::sleep(Duration::from_millis(30));
        k.prebud();
        assert_eq!(v.join().unwrap(), None);
    }

    /// H98: `hwdec` od aplikácie – predvolené `no` (ako mpv) výber dekodéra nemení, nastavené áno, zmazané nie.
    #[test]
    fn hwdec_od_aplikacie() {
        let k = Klient::novy();
        assert_eq!(k.citaj("hwdec"), Ok(Hodnota::text("no")));
        assert_eq!(k.hwdec_aplikacie(), None);
        k.nastav("hwdec", Hodnota::text("no")).unwrap();
        assert_eq!(k.hwdec_aplikacie().as_deref(), Some("no"));
        k.nastav("options/hwdec", Hodnota::text("auto")).unwrap();
        assert_eq!(k.hwdec_aplikacie().as_deref(), Some("auto"));
        k.zmaz("hwdec").unwrap();
        assert_eq!(k.hwdec_aplikacie(), None);
        k.nastav("lyra-dekoder", Hodnota::text("sw")).unwrap();
        assert_eq!(k.hodnota("lyra-dekoder"), Hodnota::text("sw"));
        assert!(k.nastav("lyra-dekoder", Hodnota::text("cuda")).is_err());
    }

    #[test]
    fn podvlastnosti_a_posun() {
        let k = Klient::novy();
        assert_eq!(k.citaj("decoder-list/0/codec"), Ok(Hodnota::text("h264")));
        assert!(matches!(k.citaj("decoder-list/count"), Ok(Hodnota::Cislo(n)) if n > 1));
        assert_eq!(k.citaj("options/idle"), Ok(Hodnota::text("yes")));
        assert_eq!(k.citaj("nic-take"), Err(Chyba::VlastnostNenajdena));
        assert_eq!(k.citaj("time-pos"), Err(Chyba::VlastnostNedostupna));
        assert_eq!(rozober_posun("1.5000", "absolute").unwrap(), (CielPosunu::Cas(1.5), None));
        assert_eq!(rozober_posun("-5", "").unwrap(), (CielPosunu::Relativne(-5.0), None));
        assert_eq!(
            rozober_posun("50", "absolute-percent+exact").unwrap(),
            (CielPosunu::Percenta(50.0), Some(true))
        );
        assert!(rozober_posun("x", "absolute").is_err());
        assert!(rozober_posun("1", "zle").is_err());
    }
}
