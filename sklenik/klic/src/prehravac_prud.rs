//! Režim **`klic --prehraj --prud`** – živá stanica IPTV v prehrávači filmu (A6), prúd D (I2, `lyra-prud`).
//!
//! - **Úloha len štandardným vstupom** (`lyra_prud::UlohaPrudu`): adresa (aj s menom a heslom Xtream) a hlavičky
//!   stanice nie sú v argumentoch ani v zázname. **Ďalšia úloha na tom istom vstupe = prepnutie stanice** v tom
//!   istom procese (A, #23 7409702710): staré spojenie sa zavrie pred novým (Xtream s jedným spojením).
//! - Zdroj zo siete vo vlákne: MPEG-TS cez HTTP (`ZivyPrud` – nové pripojenie po výpadku) alebo HLS (aj AES-128);
//!   slučka prehrávača nečaká na sieť.
//! - **Výstup:** riadok `FILM` so `subor=prud` (adresa nikdy); pri zmene názvu skladby (ICY)
//!   `PRUD_SKLADBA nazov=<text>` (zakódovaný ako v odkaze).
//! - **H75 – živá stanica neskončí sama:** po výpadku siete HLS aj MPEG-TS cez HTTP skúšajú znova donekonečna
//!   (0,5 s → 1 s → 2 s → 4 s, potom stále 4 s); pokus ide do záznamu ako
//!   `FILM_OBNOVA pokus=<n> cakanie_ms=<n> skok_na_okraj=ano|nie prud=obraz|zvuk` (`lyra_prud::Obnova::riadok` – len
//!   počty, bez adresy; H104: len 1., 2., 5., 10. pokus, potom raz za minútu – `lyra_prud::RiedenieObnovy`; H114: obraz
//!   a samostatný zvuk HLS každý so svojím číslom pokusu a riedením). Koniec len Stop alebo
//!   prepnutie stanice. Ďalšie riadky z HLS (`HLS: zvukových vydaní …`) idú do záznamu tak, ako ich pošle
//!   `lyra_prud::VolbyHls::hlasenie` (len počty a jazyky, nikdy adresa).
//! - Obrazovka (KMS) ostáva medzi stanicami (fáza 2, 237666b).
//! - **H51:** stanica skončila sama (chyba, koniec prúdu) a ďalšia úloha nečaká → proces skončí (nespí na kanáli
//!   úloh); `STOP` aj ďalšia úloha prerušia aj otváranie stanice ([`PRERUSENE`]).
//! - **H51b:** pred každou stanicou riadok `FILM_OTVARA najviac_s=30` ([`riadok_otvarania`]) – poistka KLÍČA po
//!   prepnutí počká na otvorenie; nefatálne chyby (OSD) ako `FILM_UPOZORNENIE` – stanica hrá ďalej.
//! - **H80 – jazyk zvuku za behu:** riadok `PRUD_ZVUK dalsi|predosly` od hostiteľa ([`StanicaPrudu::zvuk`]) prepne
//!   zvukové vydanie HLS alebo zvukový PID MPEG-TS bez prerušenia obrazu (`lyra_prud::VolbaZvuku`). Do záznamu
//!   `IPTV: zvukov N, hrá <jazyk> (i/N)` po otvorení a `IPTV: zvuk <jazyk> (i/N)` po prepnutí; hostiteľovi
//!   `PRUD_ZVUK_VOLBA jazyk=<jazyk>` (zapamätá si ho pre stanicu). Zapamätaný jazyk prichádza v úlohe
//!   (`PRUD_JAZYK_ZVUKU`). Nový zvuk s iným kodekom sa bez prerušenia prepnúť nedá – stanica sa otvorí znova
//!   s novým jazykom ([`StanicaPrudu::znova_s_jazykom`]). **H104:** prepnutie, ktoré sa nepodarilo (zvukový zoznam
//!   sa neotvoril), vráti správu na obrazovke na jazyk, ktorý naozaj hrá, a do záznamu `IPTV: zvuk ostáva <jazyk>`.
//! - **Rozpísané číslo stanice nad obrazom** (I4, návrh F): riadky `PRUD_CISLO` od hostiteľa ([`lyra_prud::cislo_z_riadku`])
//!   → panel C `tv::iptv::CisloStanice` v rovine OSD ([`OsdCisla`]); prekreslí sa len pri zmene, skrytie rovinu
//!   vypne. Bez obrazovky (rádio) kreslí zoznam staníc hostiteľ.
//! - **H202 – panel stanice po prepnutí** (vlastník 10. 12. 19:59: „na chvíľu číslo a názov stanice, zladiť s logom“):
//!   hostiteľ po každom spustení a prepnutí stanice pošle `PRUD_STANICA <číslo> <dĺžka>` a za ním telo (meno,
//!   relácia, logo – [`zapis_panel_stanice`]); prehrávač ukáže panel `tv::iptv::PanelStanice` na mieste čísla
//!   a skryje ho [`STANICA_OSD`] po prvej snímke stanice (len výrez panela, žiadne celé prekreslenie).
//! - **H85 – kreslenie roviny OSD (`RovinaArgb`, ako S3 od H84):** trvalá pamäť roviny od prvého kola s obrazovkou
//!   (aj medzi stanicami), prekreslí sa len zmenený výrez (panel čísla stanice, panel zvuku) a do KMS ide len ten
//!   výrez – v slučke žiadna nová pamäť. Čas kola hostiteľa (OSD, ICY, zvuk) je v `FILM_TEPLO … osd_ms=` (H81).

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lyra_prud::{
    CisloPrudu, HlasenieObnovy, Obnova, OtvorenyPrud, RiedenieObnovy, UlohaPrudu, VolbaZvuku, VolbyHls,
    VolbyVlakna, VolbyZiveho, otvor_prud, predvoleny_rozpocet, volba_zvuku,
};
use orchidea_media::kontajner::Kontajner;
use orchidea_media::prehravanie::Prehravanie;
use orchidea_tv::iptv::{CisloStanice, PanelStanice, RozpisaneCislo};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::navigacia::Obdlznik;
use orchidea_tv::s3::RovinaArgb;

use crate::kms::Kms;

/// Rozmery roviny OSD (ako pri S3).
const OSD_W: u32 = 1920;
const OSD_H: u32 = 1080;

/// Najdlhšie čakanie na otvorenie stanice (prvé bajty, formát). H51b: verejné – poistka KLÍČA po `FILM_OTVARA`
/// počká najviac toľko a rezervu.
pub const OTVORENIE: Duration = Duration::from_secs(30);

/// **H122:** riadok denníka po prepnutí stanice bez čiernej – ako dlho ostala posledná snímka predošlej stanice na
/// obrazovke, kým ju nahradila prvá snímka novej (od konca predošlej po prepnutie na prvú snímku).
pub fn riadok_prepnutia(drzana: std::time::Duration) -> String {
    format!("IPTV: prepnutie stanice – prvá snímka {} ms (stará snímka držaná)", drzana.as_millis())
}

/// H51b: riadok pred otvorením stanice – hostiteľ (Domov) ho prepošle KLÍČU, ktorého poistka po konci prehrávania
/// (`FILM_VYSLEDOK … stav=ok` pri prepnutí) počká na otvorenie ďalšej stanice, nie len 20 s.
pub fn riadok_otvarania() -> String {
    format!("FILM_OTVARA najviac_s={}", OTVORENIE.as_secs())
}
/// Ako často sa pozrieť na názov skladby.
const KOLO: Duration = Duration::from_millis(500);
/// H51: otváranie stanice prerušil hostiteľ (Stop alebo ďalšia stanica) – nie chyba stanice, `FILM_CHYBA` sa nepíše.
pub const PRERUSENE: &str = "prúd: otváranie prerušené (Stop alebo ďalšia stanica)";

/// Stanica v prehrávači: otvorenie zdroja a názov skladby (ICY).
pub struct StanicaPrudu {
    uloha: UlohaPrudu,
    otvoreny: RefCell<Option<OtvorenyPrud>>,
    kolo: Cell<Option<Instant>>,
    /// H80: voľba zvuku otvoreného prúdu a vydanie, ktoré už je v zázname
    volba: RefCell<Option<Arc<VolbaZvuku>>>,
    ohlasene: Cell<Option<usize>>,
    /// H80: prepnutie si vyžiadal vlastník (po ňom `PRUD_ZVUK_VOLBA` hostiteľovi)
    ziadane: Cell<bool>,
    /// H80: správa o zvuku pre OSD (vybaví [`StanicaPrudu::osd_zvuku`])
    osd: RefCell<Option<(Vec<lyra_prud::ZvukoveVydanie>, usize)>>,
}

impl StanicaPrudu {
    pub fn nova(uloha: UlohaPrudu) -> Result<StanicaPrudu, String> {
        // bez platného času sa HTTPS neoveruje – chyba hneď, nie až pri otvorení
        crate::prehravac_s3::overenie(&uloha.adresa)?;
        Ok(StanicaPrudu {
            uloha,
            otvoreny: RefCell::new(None),
            kolo: Cell::new(None),
            volba: RefCell::new(None),
            ohlasene: Cell::new(None),
            ziadane: Cell::new(false),
            osd: RefCell::new(None),
        })
    }

    /// Otvorí kontajner (vo vlákne `lyra-prud`; tu sa čaká na prvé bajty). Druhé volanie (výstup zvuku sa nedal
    /// otvoriť) zavrie predošlé spojenie. H51: `prerusit` sa pýta v každom kole čakania (20 ms) – `true` (Stop alebo
    /// ďalšia stanica od hostiteľa) skončí čakanie hneď chybou [`PRERUSENE`]; vlákno siete (DNS, spojenie) skončí
    /// samo, nikto naň nečaká.
    pub fn otvor(&self, prerusit: &dyn Fn() -> bool) -> Result<Box<dyn Kontajner>, String> {
        self.zastav();
        let overenie = crate::prehravac_s3::overenie(&self.uloha.adresa)?;
        let vlakno = VolbyVlakna { najviac_bajtov: predvoleny_rozpocet(), ..VolbyVlakna::default() };
        // H75: obnova po výpadku do záznamu (z vlákna siete – riadok je celý, println! zamyká výstup); H104: len
        // 1., 2., 5., 10. pokus, potom raz za minútu (trvalý výpadok skúša každé 4 s – ~900 riadkov za hodinu);
        // H114: obraz a samostatný zvuk sa riedia zvlášť (`prud=obraz|zvuk`)
        let riedenie = Arc::new(RiedenieObnovy::default());
        let hlasenie: HlasenieObnovy = Arc::new(move |o: &Obnova| {
            if riedenie.zapisat(o) {
                println!("{}", o.riadok());
            }
        });
        let zivy = VolbyZiveho { hlasenie_obnovy: Some(hlasenie.clone()), ..VolbyZiveho::default() };
        // H80: voľba zvuku – zapamätaný jazyk stanice z úlohy, inak (H83) poradie jazykov z nastavení Domova
        let volba = VolbaZvuku::s_poradim(self.uloha.jazyk_zvuku.as_deref(), &self.uloha.poradie_jazykov);
        let volby_hls = VolbyHls {
            hlasenie_obnovy: Some(hlasenie),
            hlasenie: Some(Arc::new(|r: &str| println!("{r}"))),
            volba_zvuku: Some(volba.clone()),
            ..VolbyHls::default()
        };
        let mut o =
            otvor_prud(&self.uloha, overenie, vlakno, zivy, volby_hls).map_err(|e| format!("prúd: {e}"))?;
        let zaciatok = Instant::now();
        let k = loop {
            if let Some(r) = o.otvaranie.hotove() {
                break r.map_err(|e| format!("prúd: {e}"))?;
            }
            if prerusit() {
                o.zastav();
                return Err(PRERUSENE.into());
            }
            if zaciatok.elapsed() >= OTVORENIE {
                o.zastav();
                return Err(format!("prúd: otvorenie trvá dlhšie ako {} s", OTVORENIE.as_secs()));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        *self.otvoreny.borrow_mut() = Some(o);
        volba.nastav_frontu(Arc::new(k.zasah_fronty()));
        let v = volba.vydania();
        if v.len() >= 2
            && let Some(i) = volba.aktualne()
        {
            println!("IPTV: zvukov {}, hrá {}", v.len(), volba_zvuku::popis(&v, i));
        }
        self.ohlasene.set(volba.aktualne());
        self.ziadane.set(false);
        *self.volba.borrow_mut() = Some(volba);
        Ok(Box::new(k))
    }

    /// H80: vlastník chce ďalší (`krok` 1) alebo predošlý (−1) jazyk zvuku – prepne vlákno prúdu pri najbližšom
    /// pakete (bez prerušenia obrazu). Stanica s jedným zvukom: len riadok do záznamu.
    pub fn zvuk(&self, krok: isize) {
        let Some(v) = self.volba.borrow().clone() else { return };
        let vydania = v.vydania();
        match v.dalsie(krok) {
            Some(i) => {
                self.ziadane.set(true);
                println!("IPTV: zvuk – prepínam na {}", volba_zvuku::popis(&vydania, i));
                // hneď na obrazovku (prepnutie trvá zlomok sekundy – stiahnutie nového zoznamu)
                *self.osd.borrow_mut() = Some((vydania, i));
            }
            None => println!("IPTV: zvuk – stanica má jeden zvuk (nie je na výber)"),
        }
    }

    /// H80: úloha tej istej stanice s novým jazykom, keď sa zvuk bez prerušenia prepnúť nedal (iný kodek) –
    /// prehrávač ju otvorí znova (ako prepnutie stanice).
    pub fn znova_s_jazykom(&self) -> Option<UlohaPrudu> {
        let v = self.volba.borrow().clone()?;
        let i = v.znova()?;
        let jazyk = v.vydania().get(i)?.jazyk.clone()?;
        println!("{}", volba_zvuku::riadok_volby(&jazyk));
        Some(UlohaPrudu { jazyk_zvuku: Some(jazyk), ..self.uloha.clone() })
    }

    /// H80: text správy o zvuku pre OSD, ak sa od posledného volania zmenil (žiadosť alebo hotové prepnutie).
    pub fn osd_zvuku(&self, j: orchidea_tv::texty::Jazyk) -> Option<String> {
        let (v, i) = self.osd.borrow_mut().take()?;
        Some(text_zvuku(&v, i, j))
    }

    /// H80: hlásenia voľby zvuku a hotové prepnutie (v každom kole – jeden zámok, nič nečaká). H104: neúspešné
    /// prepnutie vráti správu na obrazovke na jazyk, ktorý naozaj hrá (OSD ukázalo žiadaný hneď pri stlačení).
    fn kolo_zvuku(&self) {
        let Some(v) = self.volba.borrow().clone() else { return };
        for r in v.hlasenia() {
            println!("{r}");
        }
        if v.neuspech().is_some()
            && let Some(i) = v.aktualne()
        {
            let vydania = v.vydania();
            println!("IPTV: zvuk ostáva {}", volba_zvuku::popis(&vydania, i));
            *self.osd.borrow_mut() = Some((vydania, i));
        }
        let a = v.aktualne();
        if a == self.ohlasene.get() {
            return;
        }
        self.ohlasene.set(a);
        let vydania = v.vydania();
        let Some(i) = a else { return };
        println!("IPTV: zvuk {}", volba_zvuku::popis(&vydania, i));
        if self.ziadane.get() {
            *self.osd.borrow_mut() = Some((vydania.clone(), i));
        }
        if self.ziadane.get()
            && let Some(j) = vydania.get(i).and_then(|x| x.jazyk.as_deref())
        {
            println!("{}", volba_zvuku::riadok_volby(j));
        }
    }

    /// Volá slučka prehrávača v každom kole – názov skladby (ICY) najviac 2× za sekundu.
    pub fn kolo(&self, _p: &Prehravanie, _posunov: u64) {
        self.kolo_zvuku();
        let teraz = Instant::now();
        if self.kolo.get().is_some_and(|k| teraz.duration_since(k) < KOLO) {
            return;
        }
        self.kolo.set(Some(teraz));
        if let Some(z) = self.otvoreny.borrow().as_ref().and_then(|o| o.zivy.as_ref())
            && z.zmena_nazvu()
            && let Some(n) = z.nazov_skladby()
        {
            println!("PRUD_SKLADBA nazov={}", orchidea_media::odkaz::zakoduj(&n));
        }
    }

    /// Zavrie spojenie (koniec alebo prepnutie stanice).
    pub fn zastav(&self) {
        if let Some(o) = self.otvoreny.borrow_mut().take() {
            o.zastav();
        }
        *self.volba.borrow_mut() = None;
    }
}

impl Drop for StanicaPrudu {
    fn drop(&mut self) {
        self.zastav();
    }
}

/// Rozpísané číslo stanice nad obrazom (I4): drží panel C a kreslí ho do roviny OSD len pri zmene. H80: aj krátka
/// správa o zvuku („Zvuk: Deutsch (3/3)“) vľavo hore, skryje sa po [`ZVUK_OSD`].
///
/// H85: kreslí do trvalej roviny [`RovinaArgb`] (ako OSD S3, H84) – len zmenený výrez (panel čísla, panel zvuku)
/// a do KMS ide len ten výrez; v slučke žiadna nová pamäť. Predtým každé prekreslenie kreslilo celú rovinu
/// 1920 × 1080 dvakrát (`argb_roviny`) a robilo 8 MB `Vec<u8>`.
pub struct OsdCisla {
    cislo: CisloStanice,
    vzhlad: Vzhlad<'static>,
    zapnute: bool,
    bez_osd: bool,
    /// H80: správa o zvuku a odkedy je na obrazovke; nová čakajúca na kolo
    zvuk: Option<(String, Instant)>,
    zvuk_novy: Option<String>,
    /// H85: trvalá rovina – od prvého kola s obrazovkou, ktorá rovinu OSD má, kým je obrazovka (aj medzi stanicami)
    rovina: Option<RovinaArgb>,
    /// H85: výrez nakreslený do roviny, ktorý ešte nešiel do KMS (rovina bola vypnutá) – pošle sa pri zapnutí
    neodoslane: Option<(u32, u32, u32, u32)>,
    /// **H202:** nový panel stanice čakajúci na kolo; kedy prišiel na obrazovku a od kedy stanica ukazuje obraz
    stanica_nova: Option<PanelStanice>,
    stanica_prisla: Option<Instant>,
    stanica_obraz: Option<Instant>,
}

/// H80: ako dlho je správa o zvuku nad obrazom.
pub const ZVUK_OSD: Duration = Duration::from_secs(3);

/// **H202:** ako dlho je panel stanice nad obrazom – od prvej zobrazenej snímky stanice (vlastník: „na chvíľu“,
/// ~3 s ako v iných programoch IPTV).
pub const STANICA_OSD: Duration = Duration::from_secs(3);

/// **H202:** panel stanice zmizne najneskôr takto dlho po príchode, aj keď stanica obraz neukázala (rádio, chyba).
pub const STANICA_OSD_NAJDLHSIE: Duration = Duration::from_secs(12);

/// **H202 (vlastník 10. 12. 20:03, stanica 23 vysiela len niekedy – server odpovie HTTP 400): obrazovku drží
/// hostiteľ, kým stanica nie je otvorená.** Hostiteľ (zoznam staníc IPTV) spustí prehrávač s touto premennou
/// prostredia a obrazovku (zoznam staníc) si nechá. Prehrávač si ju vypýta riadkom [`RIADOK_ZIADOST_OBRAZOVKY`] až
/// pred prvým otvorením KMS (stanica otvorená, má obraz); hostiteľ ju pustí a odpovie [`RIADOK_OBRAZOVKA_VOLNA`].
/// Stanica, ktorá sa neotvorí (nevysiela, server odmietol), tak obrazovku vôbec nezoberie – zoznam ostane a ukáže
/// hlásenie, bez čiernej a bez nového nastavenia režimu televízora.
pub const PREMENNA_OBRAZOVKY: &str = "KLIC_OBRAZOVKU_DRZI_HOSTITEL";
/// H202: prehrávač žiada obrazovku (pred prvým otvorením KMS).
pub const RIADOK_ZIADOST_OBRAZOVKY: &str = "PRUD_OBRAZOVKA";
/// H202: hostiteľ obrazovku pustil.
pub const RIADOK_OBRAZOVKA_VOLNA: &str = "PRUD_OBRAZOVKA_VOLNA";
/// **H205 d2:** hostiteľ obrazovku nepustí (Stop, Späť alebo Domov počas otvárania) – prehrávač skončí bez karty.
pub const RIADOK_OBRAZOVKA_NIE: &str = "PRUD_OBRAZOVKA_NIE";
/// **H205 D1:** text chyby, keď hostiteľ obrazovku nepustil ani po [`CAKANIE_NA_OBRAZOVKU`] – hostiteľ podľa neho
/// ukáže hlásenie (kartu prehrávač naslepo neotvára: pri držanej karte by jadro režim nedovolilo).
pub const CHYBA_OBRAZOVKY: &str = "obrazovku nepustil zoznam staníc";
/// H202, **H205 D1:** najdlhšie čakanie na odpoveď hostiteľa; potom stanica skončí chybou [`CHYBA_OBRAZOVKY`].
const CAKANIE_NA_OBRAZOVKU: Duration = Duration::from_secs(10);
/// **H205 D1:** žiadosť sa zopakuje, kým hostiteľ neodpovie (riadok sa mohol stratiť za kreslením zoznamu).
const OPAKOVANIE_ZIADOSTI: Duration = Duration::from_secs(1);
/// H205 D1: ako často sa pri čakaní pozrie Stop a ďalšia stanica.
const KOLO_CAKANIA: Duration = Duration::from_millis(100);
/// H202: po odpovedi hostiteľa krátka rezerva pred otvorením karty (2–3 snímky pri 50/60 Hz).
const PO_ODOVZDANI_OBRAZOVKY: Duration = Duration::from_millis(50);

/// H202: odpovede hostiteľa na žiadosť o obrazovku (len pri [`PREMENNA_OBRAZOVKY`]): `true` = pustil, `false` = nie.
static OBRAZOVKA_HOSTITELA: std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::Receiver<bool>>> =
    std::sync::OnceLock::new();

/// H202: hostiteľ drží obrazovku (prehrávač si ju vypýta) – kanál odpovedí z čítania vstupu.
pub fn obrazovka_hostitela(odpovede: std::sync::mpsc::Receiver<bool>) {
    let _ = OBRAZOVKA_HOSTITELA.set(std::sync::Mutex::new(odpovede));
}

/// H202: drží obrazovku hostiteľ (kým si ju prehrávač nevypýta)?
pub fn obrazovku_drzi_hostitel() -> bool {
    OBRAZOVKA_HOSTITELA.get().is_some()
}

/// H202: odpoveď hostiteľa z riadku vstupu (`Some(true)` = pustil, `Some(false)` = nie, `None` = iný riadok).
pub fn odpoved_obrazovky(r: &str) -> Option<bool> {
    match r {
        RIADOK_OBRAZOVKA_VOLNA => Some(true),
        RIADOK_OBRAZOVKA_NIE => Some(false),
        _ => None,
    }
}

/// **H202:** pred prvým otvorením KMS – ak obrazovku drží hostiteľ, vypýtať si ju a počkať na odpoveď; inak nič.
/// **H205 D1:** `prerusit` (Stop, ďalšia stanica) sa pozerá počas čakania; bez odpovede sa kartu neotvára naslepo
/// – chyba [`CHYBA_OBRAZOVKY`].
pub fn vypytaj_obrazovku(hlas: &dyn Fn(&str), prerusit: &mut dyn FnMut() -> bool) -> Result<(), String> {
    let Some(rx) = OBRAZOVKA_HOSTITELA.get() else { return Ok(()) };
    let rx = rx.lock().unwrap_or_else(|e| e.into_inner());
    vypytaj_obrazovku_z(&rx, hlas, prerusit, CAKANIE_NA_OBRAZOVKU, OPAKOVANIE_ZIADOSTI)
}

/// **H205 d1:** ako [`vypytaj_obrazovku`] s kanálom odpovedí a časmi (skúšky bez globálneho stavu). Stará odpoveď
/// sa zahodí; žiadosť sa zopakuje po `opakovat`; `Disconnected` (hostiteľ preč) = hneď ďalej.
pub fn vypytaj_obrazovku_z(
    rx: &std::sync::mpsc::Receiver<bool>,
    hlas: &dyn Fn(&str),
    prerusit: &mut dyn FnMut() -> bool,
    najviac: Duration,
    opakovat: Duration,
) -> Result<(), String> {
    use std::sync::mpsc::RecvTimeoutError;
    while rx.try_recv().is_ok() {}
    let od = Instant::now();
    let mut ziadost = od;
    hlas(RIADOK_ZIADOST_OBRAZOVKY);
    let vysledok = loop {
        match rx.recv_timeout(KOLO_CAKANIA.min(najviac)) {
            Ok(true) => {
                // [H] posledná zmena obrazu hostiteľa môže v jadre ešte čakať na zatemňovací interval
                std::thread::sleep(PO_ODOVZDANI_OBRAZOVKY);
                break Ok("");
            }
            Ok(false) => break Err(PRERUSENE.to_string()),
            Err(RecvTimeoutError::Disconnected) => break Ok(" (hostiteľ neodpovedal)"),
            Err(RecvTimeoutError::Timeout) => {
                if prerusit() {
                    break Err(PRERUSENE.to_string());
                }
                if od.elapsed() >= najviac {
                    break Err(format!("{CHYBA_OBRAZOVKY} ani po {} s", najviac.as_secs()));
                }
                if ziadost.elapsed() >= opakovat {
                    ziadost = Instant::now();
                    hlas(RIADOK_ZIADOST_OBRAZOVKY);
                }
            }
        }
    };
    let ms = od.elapsed().as_millis();
    match &vysledok {
        Ok(pozn) => hlas(&format!("IPTV: obrazovka od zoznamu staníc po {ms} ms{pozn}")),
        Err(e) => hlas(&format!("IPTV: obrazovka od zoznamu staníc nie (po {ms} ms) – {e}")),
    }
    vysledok.map(|_| ())
}

/// H202: začiatok riadku s panelom stanice.
pub const RIADOK_STANICE: &str = "PRUD_STANICA";

/// H202: najdlhšie telo panela stanice (meno, relácia a logo najviac `LOGO_PANELA` – ~33 kB).
const NAJVIAC_TELA_STANICE: usize = 1 << 16;

/// H202: text do riadku tela – bez riadiacich znakov (koniec riadku by rozdelil telo).
fn cisty_text(t: &str) -> String {
    t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// **H202:** panel stanice pre prehrávač: riadok `PRUD_STANICA <číslo> <dĺžka tela>` a telo – meno, relácia
/// (prázdny riadok = nie je), `<šírka> <výška>` loga (0 0 = bez loga) a body loga ARGB (u32 little-endian).
pub fn zapis_panel_stanice(w: &mut dyn std::io::Write, p: &PanelStanice) -> std::io::Result<()> {
    let mut telo = Vec::new();
    telo.extend_from_slice(cisty_text(&p.meno).as_bytes());
    telo.push(b'\n');
    telo.extend_from_slice(p.relacia.as_deref().map(cisty_text).unwrap_or_default().as_bytes());
    telo.push(b'\n');
    let logo = p.logo.as_ref().filter(|l| l.w > 0 && l.h > 0 && l.body.len() == l.w * l.h);
    match logo {
        Some(l) if 16 + l.body.len() * 4 + telo.len() <= NAJVIAC_TELA_STANICE => {
            telo.extend_from_slice(format!("{} {}\n", l.w, l.h).as_bytes());
            for b in &l.body {
                telo.extend_from_slice(&b.to_le_bytes());
            }
        }
        _ => telo.extend_from_slice(b"0 0\n"),
    }
    writeln!(w, "{RIADOK_STANICE} {} {}", p.cislo, telo.len())?;
    w.write_all(&telo)?;
    w.flush()
}

/// **H202:** hlavička panela stanice: (číslo, dĺžka tela); `None` = iný alebo chybný riadok.
/// **H205 d3:** dĺžka tela sa vráti aj nad [`NAJVIAC_TELA_STANICE`] – čítanie vstupu také telo prečíta a zahodí
/// ([`telo_panela_v_limite`]), aby sa jeho bajty nečítali ako príkazy.
pub fn hlavicka_panela(r: &str) -> Option<(u32, usize)> {
    let mut c = r.strip_prefix(RIADOK_STANICE)?.split_whitespace();
    let cislo = c.next()?.parse().ok()?;
    let dlzka: usize = c.next()?.parse().ok()?;
    c.next().is_none().then_some((cislo, dlzka))
}

/// H205 d3: telo panela s touto dĺžkou sa smie načítať do pamäte (inak sa prečíta a zahodí).
pub fn telo_panela_v_limite(dlzka: usize) -> bool {
    dlzka <= NAJVIAC_TELA_STANICE
}

/// **H202:** panel stanice z tela (opak [`zapis_panel_stanice`]); chybné logo = panel bez loga.
pub fn panel_z_tela(cislo: u32, telo: &[u8]) -> Option<PanelStanice> {
    let mut casti = telo.splitn(4, |&b| b == b'\n');
    let meno = cisty_text(&String::from_utf8_lossy(casti.next()?));
    let relacia = cisty_text(&String::from_utf8_lossy(casti.next()?));
    let rozmer = String::from_utf8_lossy(casti.next()?).to_string();
    let body = casti.next().unwrap_or_default();
    let mut r = rozmer.split_whitespace().map(|x| x.parse::<usize>().ok());
    let logo = match (r.next().flatten(), r.next().flatten()) {
        (Some(w), Some(h)) if w > 0 && h > 0 && w <= 1024 && h <= 1024 && body.len() == w * h * 4 => {
            let body = body.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            Some(orchidea_tv::s3::Plagat { body, w, h })
        }
        _ => None,
    };
    Some(PanelStanice { cislo, meno, relacia: (!relacia.is_empty()).then_some(relacia), logo })
}

/// H80: meno jazyka v ňom samom (rovnaké v každom jazyku obrazovky), inak meno vydania, inak kód.
pub fn meno_jazyka(v: &lyra_prud::ZvukoveVydanie) -> String {
    let endonym = match v.jazyk.as_deref() {
        Some("cs") => "Čeština",
        Some("sk") => "Slovenčina",
        Some("en") => "English",
        Some("de") => "Deutsch",
        Some("hu") => "Magyar",
        Some("pl") => "Polski",
        Some("fr") => "Français",
        Some("es") => "Español",
        Some("it") => "Italiano",
        _ => "",
    };
    if !endonym.is_empty() {
        return endonym.into();
    }
    v.meno
        .clone()
        .filter(|m| !m.trim().is_empty())
        .or_else(|| v.jazyk.as_ref().map(|j| j.to_uppercase()))
        .unwrap_or_else(|| "?".into())
}

/// H80: text správy o zvuku: `Zvuk: Čeština (2/3)` (slovo „Zvuk“ v jazyku obrazovky).
pub fn text_zvuku(v: &[lyra_prud::ZvukoveVydanie], i: usize, j: orchidea_tv::texty::Jazyk) -> String {
    let meno = v.get(i).map_or_else(|| "?".into(), meno_jazyka);
    format!("{}: {meno} ({}/{})", orchidea_tv::texty::text(j, "s3.osd.zvuk"), i + 1, v.len())
}

/// H80: panel správy o zvuku vľavo hore v bezpečnej ploche: (x, y, šírka, výška, účarie).
fn panel_zvuku(k: &orchidea_vzhlad::kreslic::Kreslic, text: &str) -> (f32, f32, f32, f32, f32) {
    let st = crate::nastavenia_tv::stupnica_prehravaca();
    let r = |b: f32| st.rozmer(b);
    let w = (k.sirka(text, st.text) + 2.0 * r(28.0)).min(OSD_W as f32 / 2.0);
    let zakladna = st.okraj_y() + r(16.0) + orchidea_pismo::HORE * st.text.velkost;
    let h = zakladna - orchidea_pismo::DOLE * st.text.velkost + r(16.0) - st.okraj_y();
    (st.okraj_x(), st.okraj_y(), w, h, zakladna)
}

/// H80: oblasť panela zvuku v bodoch návrhu (s rezervou na tieň). H85: body roviny dá [`RovinaArgb::vyrez`].
fn oblast_zvuku(text: &str) -> Obdlznik {
    let k = orchidea_vzhlad::kreslic::Kreslic::novy(1.0, 1.0, 1.0, 0);
    let (x, y, w, h, _) = panel_zvuku(&k, text);
    let d = orchidea_vzhlad::miery::StupnicaTv::REFERENCNA.rozmer(18.0) * 2.0 + 4.0;
    Obdlznik::novy(x - d, y - d, w + 2.0 * d, h + 2.0 * d)
}

/// H85: zjednotenie oblastí v bodoch návrhu (`None` = zatiaľ nič).
fn zjednot(z: &mut Option<Obdlznik>, o: Obdlznik) {
    *z = Some(z.map_or(o, |a| a.spoj(&o)));
}

/// H80: nakreslí panel správy o zvuku (ako panel čísla stanice: plná vyššia plocha témy, tieň, rám).
fn kresli_zvuk(k: &mut orchidea_vzhlad::kreslic::Kreslic, v: &Vzhlad, text: &str) {
    let st = crate::nastavenia_tv::stupnica_prehravaca();
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let (x, y, w, h, zakladna) = panel_zvuku(k, text);
    k.tien(x, y, w, h, r(16.0), r(18.0), t.tien.max(4));
    k.obdlznik(x, y, w, h, r(16.0), t.plocha_vyssia);
    k.ram_dnu(x, y, w, h, r(16.0), 1.0, if t.vysoky_kontrast { t.okraj_silny } else { t.okraj });
    k.text_v_strede(text, x, w, zakladna, st.text, t.text);
}

/// Spojenie dvoch obdĺžnikov roviny (x, y, šírka, výška).
fn spoj_obdlzniky(a: (u32, u32, u32, u32), b: (u32, u32, u32, u32)) -> (u32, u32, u32, u32) {
    let (x0, y0) = (a.0.min(b.0), a.1.min(b.1));
    let (x1, y1) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    (x0, y0, x1 - x0, y1 - y0)
}

impl Default for OsdCisla {
    fn default() -> Self {
        Self::nove()
    }
}

impl OsdCisla {
    pub fn nove() -> OsdCisla {
        OsdCisla {
            // H208: panel čísla stanice v ploche s okrajmi TV (premenná od procesu TV)
            cislo: CisloStanice::nove(crate::nastavenia_tv::stupnica_prehravaca()),
            vzhlad: Vzhlad {
                tema: orchidea_vzhlad::tema::TEMY[0],
                pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne,
                jazyk: crate::tv_obrazovka::jazyk_karty(),
            },
            zapnute: false,
            bez_osd: false,
            zvuk: None,
            zvuk_novy: None,
            rovina: None,
            neodoslane: None,
            stanica_nova: None,
            stanica_prisla: None,
            stanica_obraz: None,
        }
    }

    /// **H202:** panel stanice po prepnutí (nakreslí ho najbližšie kolo; zmizne [`STANICA_OSD`] po prvej snímke).
    pub fn stanica(&mut self, p: PanelStanice) {
        self.stanica_nova = Some(p);
    }

    /// **H202:** začína ďalšia stanica – čas panela sa ráta od jej prvej snímky (nie od predošlej).
    pub fn nova_stanica(&mut self) {
        self.stanica_obraz = None;
    }

    /// **H202:** čaká panel stanice na prvú snímku (hostiteľ potom zavolá [`OsdCisla::obraz_bezi`])?
    pub fn caka_na_obraz(&self) -> bool {
        self.stanica_obraz.is_none() && (self.stanica_nova.is_some() || self.cislo.stanica().is_some())
    }

    /// **H202:** stanica ukazuje obraz – od teraz beží čas panela stanice.
    pub fn obraz_bezi(&mut self, teraz: Instant) {
        if self.stanica_obraz.is_none() {
            self.stanica_obraz = Some(teraz);
        }
    }

    /// H80: jazyk OSD (slovo „Zvuk“ v správe).
    pub fn jazyk(&self) -> orchidea_tv::texty::Jazyk {
        self.vzhlad.jazyk
    }

    /// H80: krátka správa o zvuku nad obrazom (nakreslí ju najbližšie kolo, skryje sa po [`ZVUK_OSD`]).
    pub fn zvuk(&mut self, text: String) {
        self.zvuk_novy = Some(text);
    }

    /// H85: zmena stavu v kole – nové číslo (`nove`, ako pri [`OsdCisla::kolo`]), nová správa o zvuku alebo jej
    /// koniec po [`ZVUK_OSD`] od `teraz`; vráti zmenenú oblasť v bodoch návrhu (stará aj nová, `None` = nič).
    fn zmeny(&mut self, nove: Option<Option<CisloPrudu>>, teraz: Instant) -> Option<Obdlznik> {
        let mut zmena = None;
        // H80: správa o zvuku – nová, alebo po čase preč (oblasť starej aj novej)
        let stara_zvuku = self.zvuk.as_ref().map(|(t, _)| oblast_zvuku(t));
        if let Some(t) = self.zvuk_novy.take() {
            zjednot(&mut zmena, oblast_zvuku(&t));
            self.zvuk = Some((t, teraz));
            stara_zvuku.into_iter().for_each(|o| zjednot(&mut zmena, o));
        } else if self.zvuk.as_ref().is_some_and(|(_, od)| teraz.duration_since(*od) >= ZVUK_OSD) {
            self.zvuk = None;
            stara_zvuku.into_iter().for_each(|o| zjednot(&mut zmena, o));
        }
        if let Some(o) = nove.and_then(|c| self.cislo.nastav(c.map(rozpisane))) {
            zjednot(&mut zmena, o);
        }
        // H202: panel stanice – nový, alebo preč po `STANICA_OSD` od prvej snímky (najneskôr po
        // `STANICA_OSD_NAJDLHSIE` od príchodu)
        if let Some(p) = self.stanica_nova.take() {
            self.stanica_prisla = Some(teraz);
            // stanica už ukazuje obraz (☰ – obľúbená): čas panela od teraz; pri prepnutí ho ďalšia stanica spustí
            // znova od svojej prvej snímky (`nova_stanica`)
            if self.stanica_obraz.is_some() {
                self.stanica_obraz = Some(teraz);
            }
            if let Some(o) = self.cislo.nastav_stanicu(Some(p)) {
                zjednot(&mut zmena, o);
            }
        } else if self.cislo.stanica().is_some() {
            let po_obraze =
                self.stanica_obraz.is_some_and(|od| teraz.saturating_duration_since(od) >= STANICA_OSD);
            let najdlhsie = self
                .stanica_prisla
                .is_none_or(|od| teraz.saturating_duration_since(od) >= STANICA_OSD_NAJDLHSIE);
            if po_obraze || najdlhsie {
                // pod rozpísaným číslom sa nekreslí (`None`) – oblasť zmení až číslo
                if let Some(o) = self.cislo.nastav_stanicu(None) {
                    zjednot(&mut zmena, o);
                }
                self.stanica_prisla = None;
            }
        }
        zmena
    }

    /// H85: oblasť všetkého, čo je práve nad obrazom (panel čísla a panel zvuku), v bodoch návrhu.
    fn oblast_panelov(&self) -> Option<Obdlznik> {
        // H202: rozpísané číslo alebo panel stanice
        let mut o = self.cislo.oblast();
        if let Some((t, _)) = &self.zvuk {
            zjednot(&mut o, oblast_zvuku(t));
        }
        o
    }

    /// Nakreslí panel čísla a správu o zvuku – na celú rovinu alebo (H85) len do výrezu (kreslič s orezaním).
    fn kresli(&self, k: &mut orchidea_vzhlad::kreslic::Kreslic) {
        self.cislo.kresli_do(k, &self.vzhlad);
        if let Some((t, _)) = &self.zvuk {
            kresli_zvuk(k, &self.vzhlad, t);
        }
    }

    /// H85: prekreslí oblasť `o` (body návrhu) v rovine `r`; vráti výrez v bodoch roviny (`None` = prázdny).
    fn prekresli(&self, r: &mut RovinaArgb, o: Obdlznik) -> Option<(u32, u32, u32, u32)> {
        let z = r.vyrez(o);
        if z.2 == 0 || z.3 == 0 {
            return None;
        }
        r.prekresli(z, |k| self.kresli(k));
        Some((z.0 as u32, z.1 as u32, z.2 as u32, z.3 as u32))
    }

    /// Kolo slučky: `nove` = posledný riadok `PRUD_CISLO` z kola (`None` = bez zmeny, `Some(None)` = skryť).
    pub fn kolo(&mut self, nove: Option<Option<CisloPrudu>>, kms: Option<&mut Kms>) {
        let Some(kms) = kms else {
            // bez obrazovky (rádio): zapamätať, kresliť bude hostiteľ
            if let Some(c) = nove {
                self.cislo.nastav(c.map(rozpisane));
            }
            self.zapnute = false;
            self.zvuk = None;
            self.zvuk_novy = None;
            // H202: panel stanice bez obrazovky nie (rádio – zoznam staníc kreslí hostiteľ)
            self.stanica_nova = None;
            self.cislo.nastav_stanicu(None);
            // H85: bez obrazovky ani pamäť roviny; s obrazovkou vznikne nová a nakreslí sa do nej, čo práve je
            self.rovina = None;
            self.neodoslane = None;
            return;
        };
        // H85: trvalá rovina od prvého kola s obrazovkou, ktorá rovinu OSD má (ako S3, H84). Nová je celá
        // priehľadná – nakreslí sa do nej len to, čo práve je (číslo zadané skôr, ako sa dalo kresliť); do KMS
        // prvýkrát celá (pamäť obrazu roviny potom presne zodpovedá rovine)
        if self.rovina.is_none() && !self.bez_osd && kms.osd_mozne() {
            let mut r = RovinaArgb::nova(1.0);
            if let Some(o) = self.oblast_panelov() {
                self.prekresli(&mut r, o);
            }
            self.rovina = Some(r);
            self.neodoslane = Some((0, 0, OSD_W, OSD_H));
        }
        let bez_noveho = nove.is_none();
        let zmena = self.zmeny(nove, Instant::now());
        if bez_noveho && zmena.is_none() {
            return;
        }
        if self.bez_osd {
            return;
        }
        // H85: len zmenený výrez do trvalej roviny (bez novej pamäte); pamäť roviny ostáva zhodná so stavom aj pri
        // vypnutej rovine – do KMS pôjde pri najbližšom zobrazení
        if let (Some(o), Some(mut r)) = (zmena, self.rovina.take()) {
            if let Some(z) = self.prekresli(&mut r, o) {
                self.neodoslane = Some(self.neodoslane.map_or(z, |a| spoj_obdlzniky(a, z)));
            }
            self.rovina = Some(r);
        }
        if !kms.osd_mozne() {
            return;
        }
        // H202: nič nad obrazom (ani panel stanice) – rovina preč
        if self.cislo.oblast().is_none() && self.zvuk.is_none() {
            if self.zapnute {
                if let Err(e) = kms.skry_osd() {
                    println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: stanica hrá ďalej bez čísla nad obrazom
                }
                self.zapnute = false;
            }
            return;
        }
        // do KMS len nakreslený výrez (pri zapnutí aj to, čo sa nakreslilo počas vypnutej roviny)
        let z = match self.neodoslane.take() {
            Some(z) => z,
            None if !self.zapnute => (0, 0, OSD_W, OSD_H),
            None => return,
        };
        let Some(r) = self.rovina.as_ref() else { return };
        match kms.zobraz_osd(r.bajty(), OSD_W, OSD_H, z) {
            Ok(()) => self.zapnute = true,
            Err(e) => {
                println!("FILM_UPOZORNENIE OSD: {e}"); // H51b: stanica hrá ďalej bez čísla nad obrazom
                self.bez_osd = true;
                self.rovina = None; // pamäť späť – rovina sa už nepoužije
            }
        }
    }
}

fn rozpisane(c: CisloPrudu) -> RozpisaneCislo {
    RozpisaneCislo { cislo: c.cislo, cislic: c.cislic, meno: c.meno }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex};

    /// Rámce ADTS (AAC LC 44,1 kHz) – kontajner ich rozpozná, dekódovať netreba.
    fn adts(ramcov: usize) -> Vec<u8> {
        (0..ramcov)
            .flat_map(|k| {
                let n = 150 + k % 100;
                let mut v = vec![k as u8; n];
                v[..7].copy_from_slice(&[
                    0xFF,
                    0xF1,
                    (1 << 6) | (4 << 2),
                    (2 << 6) | ((n >> 11) as u8 & 3),
                    (n >> 3) as u8,
                    ((n as u8 & 7) << 5) | 0x1F,
                    0xFC,
                ]);
                v
            })
            .collect()
    }

    /// Živý server: odpoveď bez dĺžky, údaje a potom spojenie drží otvorené, kým ho klient nezavrie. Vráti port
    /// a hlavičky žiadostí.
    fn server(data: Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ziadosti = Arc::new(Mutex::new(Vec::new()));
        let z = ziadosti.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (d, z) = (data.clone(), z.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut h = String::new();
                    let mut riadok = String::new();
                    while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                        h.push_str(&riadok);
                        riadok.clear();
                    }
                    z.lock().unwrap().push(h);
                    let mut s = s;
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/aac\r\n\r\n");
                    let _ = s.write_all(&d);
                    // živý prúd: čaká, kým klient nezavrie (čítanie vráti 0)
                    let _ = std::io::Read::read(&mut s, &mut [0u8; 1]);
                });
            }
        });
        (port, ziadosti)
    }

    #[test]
    fn stanica_zo_siete_s_hlavickami() {
        let (port, ziadosti) = server(adts(2000));
        let u = UlohaPrudu::nova(
            &format!("http://127.0.0.1:{port}/live/meno/heslo/7.ts"),
            vec![("User-Agent".into(), "Stanica/2".into())],
        );
        let st = StanicaPrudu::nova(u).unwrap();
        let mut k = st.otvor(&|| false).unwrap();
        assert_eq!(k.stopy()[0].kodek, orchidea_media::stopa::Kodek::Aac);
        let zaciatok = Instant::now();
        let mut paketov = 0;
        while paketov < 100 {
            match k.dalsi_paket().unwrap() {
                Some(_) => paketov += 1,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(20));
        }
        // druhé otvorenie (napr. bez zvuku) zavrie prvé spojenie
        let _k2 = st.otvor(&|| false).unwrap();
        st.zastav();
        let z = ziadosti.lock().unwrap();
        assert_eq!(z.len(), 2);
        assert!(
            z.iter().all(|h| h.contains("User-Agent: Stanica/2\r\n") && h.contains("Icy-MetaData: 1\r\n"))
        );
    }

    /// H104: server súborov (HTTP/1.1, `Connection: close`); cesta, ktorú nemá, → 404.
    fn server_suborov(subory: std::collections::HashMap<String, Vec<u8>>) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let subory = Arc::new(subory);
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let d = subory.clone();
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut prvy = String::new();
                    let mut riadok = String::new();
                    while r.read_line(&mut riadok).is_ok_and(|n| n > 2) {
                        if prvy.is_empty() {
                            prvy = riadok.clone();
                        }
                        riadok.clear();
                    }
                    let cesta = prvy.split(' ').nth(1).unwrap_or("/");
                    let mut s = s;
                    let _ = match d.get(cesta) {
                        Some(t) => s
                            .write_all(
                                format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    t.len()
                                )
                                .as_bytes(),
                            )
                            .and_then(|_| s.write_all(t)),
                        None => s.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        ),
                    };
                });
            }
        });
        port
    }

    /// H103 nález 6: prepnutie zvuku sa nepodarí (anglický zvukový zoznam server nemá) – správa na obrazovke sa
    /// vráti na jazyk, ktorý naozaj hrá (predtým ostala na žiadanom, hoci hrala čeština).
    #[test]
    fn h104_neuspesne_prepnutie_zvuku_osd_spat() {
        let zoznam = |p: &str| {
            let mut t = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n");
            for k in 0..3 {
                t += &format!("#EXTINF:1.0,\n{p}{k}.aac\n");
            }
            t.into_bytes()
        };
        let mut subory = std::collections::HashMap::from([
            (
                "/k/hlavny.m3u8".to_string(),
                "#EXTM3U\n\
                 #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"en\",NAME=\"English\",DEFAULT=YES,URI=\"en.m3u8\"\n\
                 #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",LANGUAGE=\"cs\",NAME=\"Cesky\",URI=\"cs.m3u8\"\n\
                 #EXT-X-STREAM-INF:BANDWIDTH=200000,CODECS=\"mp4a.40.2\",AUDIO=\"a\"\nv.m3u8\n"
                    .as_bytes()
                    .to_vec(),
            ),
            ("/k/v.m3u8".to_string(), zoznam("v")),
            ("/k/cs.m3u8".to_string(), zoznam("cs")),
        ]);
        for k in 0..3 {
            subory.insert(format!("/k/v{k}.aac"), adts(43));
            subory.insert(format!("/k/cs{k}.aac"), adts(43));
        }
        let port = server_suborov(subory);
        let u = UlohaPrudu::nova(&format!("http://127.0.0.1:{port}/k/hlavny.m3u8"), Vec::new());
        let st = StanicaPrudu::nova(u).unwrap();
        let mut k = st.otvor(&|| false).unwrap();
        let sk = orchidea_tv::texty::Jazyk::Sk;
        let volba = st.volba.borrow().clone().unwrap();
        assert_eq!(volba.aktualne(), Some(1), "čeština (cs → sk → en)");
        st.kolo_zvuku();
        assert_eq!(st.osd_zvuku(sk), None);
        // ▶ – angličtina: správa hneď (prepnutie trvá zlomok sekundy)
        st.zvuk(1);
        assert_eq!(st.osd_zvuku(sk).as_deref(), Some("Zvuk: English (1/2)"));
        let zaciatok = Instant::now();
        let osd = loop {
            let _ = k.dalsi_paket();
            st.kolo_zvuku();
            if let Some(t) = st.osd_zvuku(sk) {
                break t;
            }
            assert!(zaciatok.elapsed() < Duration::from_secs(10), "správa ostala na angličtine");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(osd, "Zvuk: Čeština (2/2)", "hrá ďalej čeština");
        assert_eq!(volba.aktualne(), Some(1));
        st.zastav();
    }

    #[test]
    fn nedostupna_stanica_je_chyba() {
        // zlá adresa: chyba pri otvorení, nie pád
        let st = StanicaPrudu::nova(UlohaPrudu::nova("http://127.0.0.1:1/x.ts", Vec::new())).unwrap();
        assert!(st.otvor(&|| false).is_err());
    }

    /// H80: správa o zvuku – meno jazyka v ňom samom, inak meno vydania, inak kód; panel vľavo hore v rovine.
    #[test]
    fn sprava_o_zvuku() {
        use lyra_prud::ZvukoveVydanie;
        let v = |j: Option<&str>, m: Option<&str>| ZvukoveVydanie {
            jazyk: j.map(Into::into),
            meno: m.map(Into::into),
            ..ZvukoveVydanie::default()
        };
        let vydania = [
            v(Some("en"), None),
            v(Some("cs"), Some("Cesky")),
            v(Some("tr"), Some("Türkçe")),
            v(Some("xx"), None),
        ];
        let sk = orchidea_tv::texty::Jazyk::Sk;
        assert_eq!(text_zvuku(&vydania, 1, sk), "Zvuk: Čeština (2/4)");
        assert_eq!(text_zvuku(&vydania, 2, sk), "Zvuk: Türkçe (3/4)");
        assert_eq!(text_zvuku(&vydania, 3, orchidea_tv::texty::Jazyk::En), "Audio: XX (4/4)");
        let o = oblast_zvuku("Zvuk: Čeština (2/4)");
        let (x, y, w, h) = (o.x, o.y, o.w, o.h);
        assert!(x >= 0.0 && y >= 0.0 && x < 200.0 && y < 200.0 && w > 100.0 && h > 20.0, "{x} {y} {w} {h}");
        assert!(x + w <= OSD_W as f32 && y + h <= OSD_H as f32, "{x} {y} {w} {h}");
        assert_eq!(spoj_obdlzniky((10, 10, 10, 10), (30, 5, 10, 10)), (10, 5, 30, 15));
    }

    /// Výrez roviny 1080p pre oblasť v bodoch návrhu: zaokrúhlený navonok, orezaný na rovinu (H85:
    /// `RovinaArgb::vyrez` namiesto vlastného prevodu).
    #[test]
    fn vyrez_roviny_navonok_a_orezany() {
        let r = RovinaArgb::nova(1.0);
        assert_eq!(r.rozmer(), (OSD_W as usize, OSD_H as usize));
        assert_eq!(r.vyrez(Obdlznik::novy(10.4, 20.6, 100.2, 50.1)), (10, 20, 101, 51));
        assert_eq!(r.vyrez(Obdlznik::novy(-5.0, 1070.0, 30.0, 40.0)), (0, 1070, 25, 10));
        assert_eq!(r.vyrez(Obdlznik::novy(1900.0, 0.0, 50.0, 10.0)), (1900, 0, 20, 10));
    }

    /// H85: rovina čísla stanice a správy o zvuku – prekreslenie len zmeneného výrezu do trvalej roviny je bod po
    /// bode rovnaké ako kreslenie celej roviny (`argb_roviny`, doterajší spôsob) – v mierke 1 (1080p) aj 2/3 (720p).
    /// Kroky: číslo, správa o zvuku, iné číslo (iná šírka), dlhšia a kratšia správa, skrytie čísla, koniec správy
    /// po čase, nová rovina pri zadanom čísle (číslo zadané skôr, ako sa dalo kresliť).
    #[test]
    fn h85_vyrez_ako_cela_rovina() {
        let cislo = |n: u32, cislic: u8, meno: Option<&str>| CisloPrudu {
            cislo: n,
            cislic,
            meno: meno.map(Into::into),
        };
        for m in [1.0f32, 2.0 / 3.0] {
            let mut osd = OsdCisla::nove();
            osd.vzhlad.jazyk = orchidea_tv::texty::Jazyk::Sk;
            let mut r = RovinaArgb::nova(m);
            let (w, h) = r.rozmer();
            let t0 = Instant::now();
            let porovnaj = |osd: &OsdCisla, r: &RovinaArgb, co: &str| {
                let cela = orchidea_tv::s3::argb_roviny(m, |k| osd.kresli(k));
                let zle = (0..h)
                    .flat_map(|y| (0..w).map(move |x| (x, y)))
                    .filter(|&(x, y)| r.bod(x, y) != cela[y * w + x])
                    .count();
                assert_eq!(zle, 0, "{co} (mierka {m}): {zle} bodov iných");
            };
            let mut krok = |osd: &mut OsdCisla, nove, zvuk: Option<&str>, t: Instant, co: &str| {
                if let Some(z) = zvuk {
                    osd.zvuk(z.into());
                }
                let o = osd.zmeny(nove, t).unwrap_or_else(|| panic!("{co}: zmena bez oblasti"));
                let z = osd.prekresli(&mut r, o).expect("výrez");
                assert!((z.2 as usize) * (z.3 as usize) < w * h / 4, "{co} (mierka {m}): výrez {z:?}");
                porovnaj(osd, &r, co);
            };
            krok(&mut osd, Some(Some(cislo(7, 1, Some("Jednotka")))), None, t0, "číslo");
            krok(&mut osd, None, Some("Zvuk: Čeština (2/3)"), t0, "správa o zvuku");
            krok(&mut osd, Some(Some(cislo(123, 3, None))), None, t0, "iné číslo");
            krok(&mut osd, None, Some("Zvuk: Slovenčina, pôvodné vydanie (3/3)"), t0, "dlhšia správa");
            krok(&mut osd, None, Some("Zvuk: EN (1/3)"), t0, "kratšia správa");
            krok(&mut osd, Some(None), None, t0, "skrytie čísla");
            assert!(osd.zmeny(None, t0 + ZVUK_OSD / 2).is_none(), "správa ešte ostáva");
            krok(&mut osd, None, None, t0 + ZVUK_OSD, "koniec správy");
            assert!(osd.oblast_panelov().is_none());
            // nová rovina (ako v kole s obrazovkou): kreslí sa len oblasť toho, čo práve je
            assert!(osd.zmeny(Some(Some(cislo(42, 2, Some("Dvojka")))), t0).is_some());
            osd.zvuk("Zvuk: English (1/2)".into());
            assert!(osd.zmeny(None, t0 + ZVUK_OSD).is_some());
            let mut nova = RovinaArgb::nova(m);
            let o = osd.oblast_panelov().expect("oblasť panelov");
            osd.prekresli(&mut nova, o).expect("výrez");
            porovnaj(&osd, &nova, "nová rovina");
        }
    }

    /// **H205 d1:** protokol odovzdania obrazovky (prehrávač): odpoveď, stará odpoveď sa zahodí, opakovaná žiadosť,
    /// Stop počas čakania, hostiteľ obrazovku nepustí, hostiteľ preč (hneď ďalej), bez odpovede chyba – karta sa
    /// naslepo neotvára.
    #[test]
    fn h205_vypytanie_obrazovky() {
        use std::sync::mpsc::channel;
        let riadky = Arc::new(Mutex::new(Vec::<String>::new()));
        let r2 = Arc::clone(&riadky);
        let hlas = move |r: &str| r2.lock().unwrap().push(r.to_string());
        let ziadosti = |r: &Arc<Mutex<Vec<String>>>| {
            r.lock().unwrap().iter().filter(|x| *x == RIADOK_ZIADOST_OBRAZOVKY).count()
        };
        let ms = Duration::from_millis;
        // odpoveď po 100 ms; stará odpoveď v kanáli sa zahodí
        let (tx, rx) = channel();
        tx.send(true).unwrap();
        let t = tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(ms(100));
            t.send(true).unwrap();
        });
        let od = Instant::now();
        assert_eq!(vypytaj_obrazovku_z(&rx, &hlas, &mut || false, ms(3000), ms(1000)), Ok(()));
        assert!(od.elapsed() >= ms(140) && od.elapsed() < ms(1000), "{:?}", od.elapsed());
        // bez odpovede: žiadosť sa opakuje, po limite chyba (karta naslepo nie)
        riadky.lock().unwrap().clear();
        let e = vypytaj_obrazovku_z(&rx, &hlas, &mut || false, ms(700), ms(200)).unwrap_err();
        assert!(e.contains(CHYBA_OBRAZOVKY), "{e}");
        assert!(ziadosti(&riadky) >= 3, "opakovaná žiadosť: {:?}", riadky.lock().unwrap());
        // Stop počas čakania
        let mut kolo = 0;
        let od = Instant::now();
        let e = vypytaj_obrazovku_z(
            &rx,
            &hlas,
            &mut || {
                kolo += 1;
                kolo >= 3
            },
            ms(5000),
            ms(1000),
        );
        assert_eq!(e, Err(PRERUSENE.to_string()));
        assert!(od.elapsed() < ms(1000));
        // hostiteľ obrazovku nepustí (Stop u hostiteľa)
        tx.send(false).unwrap();
        let t = tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(ms(50));
            t.send(false).unwrap();
        });
        assert_eq!(
            vypytaj_obrazovku_z(&rx, &hlas, &mut || false, ms(3000), ms(1000)),
            Err(PRERUSENE.to_string())
        );
        // hostiteľ preč – hneď ďalej
        drop(tx);
        let od = Instant::now();
        assert_eq!(vypytaj_obrazovku_z(&rx, &hlas, &mut || false, ms(3000), ms(1000)), Ok(()));
        assert!(od.elapsed() < ms(300));
        assert_eq!(odpoved_obrazovky(RIADOK_OBRAZOVKA_VOLNA), Some(true));
        assert_eq!(odpoved_obrazovky(RIADOK_OBRAZOVKA_NIE), Some(false));
        assert_eq!(odpoved_obrazovky(RIADOK_ZIADOST_OBRAZOVKY), None);
    }

    fn panel(logo: bool) -> PanelStanice {
        PanelStanice {
            cislo: 61,
            meno: "Lúka jedna\nHD".into(),
            relacia: Some("Správy\ta počasie".into()),
            logo: logo.then(|| orchidea_tv::s3::Plagat {
                body: (0..128 * 64).map(|i| 0xFF00_0000 | i as u32).collect(),
                w: 128,
                h: 64,
            }),
        }
    }

    /// **H202:** panel stanice hostiteľ → prehrávač: hlavička a telo tam a späť (riadiace znaky v mene sú medzery,
    /// logo bod po bode); zlé hlavičky nič; chybné logo = panel bez loga.
    #[test]
    fn h202_panel_stanice_tam_a_spat() {
        for logo in [true, false] {
            let mut v = Vec::new();
            zapis_panel_stanice(&mut v, &panel(logo)).unwrap();
            let koniec = v.iter().position(|&b| b == b'\n').unwrap();
            let (cislo, dlzka) = hlavicka_panela(std::str::from_utf8(&v[..koniec]).unwrap()).unwrap();
            assert_eq!((cislo, dlzka), (61, v.len() - koniec - 1));
            let p = panel_z_tela(cislo, &v[koniec + 1..]).unwrap();
            assert_eq!(p.meno, "Lúka jedna HD");
            assert_eq!(p.relacia.as_deref(), Some("Správy a počasie"));
            assert_eq!(p.logo, panel(logo).logo);
            assert!(dlzka < NAJVIAC_TELA_STANICE);
        }
        assert_eq!(hlavicka_panela("PRUD_STANICA 1"), None);
        // H205 d3: dlhé telo – hlavička platí (telo sa prečíta a zahodí), do pamäte nie
        assert_eq!(hlavicka_panela("PRUD_STANICA 1 99999999"), Some((1, 99_999_999)));
        assert!(!telo_panela_v_limite(99_999_999) && telo_panela_v_limite(NAJVIAC_TELA_STANICE));
        assert_eq!(hlavicka_panela("PRUD_CISLO 1 2"), None);
        let p = panel_z_tela(5, b"Meno\n\n3 3\nkratke").unwrap();
        assert_eq!((p.relacia, p.logo), (None, None));
    }

    /// **H202:** panel stanice v rovine OSD – hneď po príchode, čas beží od prvej snímky stanice ([`STANICA_OSD`]),
    /// ďalšia stanica čas znova spustí; bez obrazu zmizne najneskôr po [`STANICA_OSD_NAJDLHSIE`]. Rozpísané číslo
    /// má prednosť. Prekreslený výrez je bod po bode ako celá rovina.
    #[test]
    fn h202_panel_stanice_v_osd() {
        let mut osd = OsdCisla::nove();
        osd.vzhlad.jazyk = orchidea_tv::texty::Jazyk::Sk;
        let mut r = RovinaArgb::nova(1.0);
        let t0 = Instant::now();
        osd.stanica(panel(true));
        let o = osd.zmeny(None, t0).expect("panel hneď");
        osd.prekresli(&mut r, o).expect("výrez");
        let cela = orchidea_tv::s3::argb_roviny(1.0, |k| osd.kresli(k));
        let (w, h) = r.rozmer();
        assert_eq!((0..w * h).filter(|&i| r.bod(i % w, i / w) != cela[i]).count(), 0);
        assert!(osd.caka_na_obraz());
        assert!(osd.zmeny(None, t0 + Duration::from_secs(5)).is_none(), "bez obrazu ešte ostáva");
        osd.obraz_bezi(t0 + Duration::from_secs(5));
        assert!(!osd.caka_na_obraz());
        assert!(osd.zmeny(None, t0 + Duration::from_secs(7)).is_none());
        // ďalšia stanica: čas znova od jej prvej snímky
        osd.nova_stanica();
        assert!(osd.caka_na_obraz());
        osd.obraz_bezi(t0 + Duration::from_secs(9));
        assert!(osd.zmeny(None, t0 + Duration::from_secs(11)).is_none());
        let o = osd.zmeny(None, t0 + Duration::from_secs(9) + STANICA_OSD).expect("preč po čase");
        assert!(o.w < 1000.0 && o.h < 300.0, "len výrez panela: {o:?}");
        assert!(osd.oblast_panelov().is_none());
        // ☰ počas vysielania (stanica už ukazuje obraz): nový panel – čas od jeho príchodu
        osd.stanica(panel(false));
        assert!(osd.zmeny(None, t0 + Duration::from_secs(20)).is_some());
        assert!(!osd.caka_na_obraz());
        assert!(osd.zmeny(None, t0 + Duration::from_secs(22)).is_none(), "ešte ostáva");
        assert!(osd.zmeny(None, t0 + Duration::from_secs(20) + STANICA_OSD).is_some(), "preč po čase");
        osd.nova_stanica();
        // bez obrazu (rádio, chyba): najneskôr po STANICA_OSD_NAJDLHSIE
        osd.stanica(panel(false));
        assert!(osd.zmeny(None, t0).is_some());
        assert!(osd.zmeny(None, t0 + STANICA_OSD_NAJDLHSIE).is_some());
        assert!(osd.oblast_panelov().is_none());
        // písané číslo má prednosť – panel pod ním nič nekreslí, po čísle sa vráti
        osd.stanica(panel(true));
        osd.zmeny(None, t0);
        let c = CisloPrudu { cislo: 6, cislic: 1, meno: None };
        assert!(osd.zmeny(Some(Some(c)), t0).is_some());
        let s_cislom = osd.oblast_panelov().unwrap();
        assert!(osd.zmeny(Some(None), t0).is_some());
        assert_ne!(osd.oblast_panelov(), Some(s_cislom), "zasa panel stanice");
    }
}
