// SPDX-License-Identifier: Apache-2.0
//! Vlákno, ktoré prehrávač vlastní: púšťa a ukončuje diela, posiela príkazy a pamätá si miesto. Stránka ani okno naň
//! nikdy nečakajú. V pokoji spí.

use super::prikazy::{Casovac, Druh, Kde, Pomer, Prikaz};
use super::stav::{Ohlasene, Vypnut, Zvyky, obj};
pub use hudba::Pripravena;
use hudba::{Vizualizer, Vopred};
use lyra_ladenie::hudba::{OvladanieHudby, ZvukHudby};
use orchidea_media::json::{self, Json};
use orchidea_media::limity::Limity;
use orchidea_media::{kontajner, zdroj::SuborovyZdroj};
use orchidea_prehravanie::citanie::Dopredu;
use orchidea_prehravanie::prehravac::nadvazanie::Hudba;
use orchidea_prehravanie::prehravac::titulky::popis;
use orchidea_prehravanie::prehravac::{
    Faza, Hlasitost, NejdeOtvorit, Povod, Prikaz as Povel, Stav, TitulkyKZvuku,
};
use orchidea_prehravanie::umiestnenie::Tvar;
use orchidea_stahovac::prehravanie::{
    Chvila, ChybaZdroja, Dielo, KedyTitulky, Pozeranie, Zdroj, titulky_k_zvuku, uprednostni,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

#[path = "hudba.rs"]
mod hudba;

/// Pri rýchlom prepínaní staníc alebo dielov sa otvorí až to, na čom človek chvíľu ostane; server tak dostane jednu
/// požiadavku.
const PREPINANIE: Duration = Duration::from_millis(200);
/// Dve pustenia do takejto chvíle po sebe = človek prepína.
const PREPINA: Duration = Duration::from_millis(900);
/// Hlasitosť a ostatné zvyky sa uložia, až keď sa posuvník ustáli.
const USTALENIE: Duration = Duration::from_secs(1);
/// Miesto sa počas hrania ohlási raz za minútu; slučka sa sama ozve o čosi skôr alebo neskôr.
const MIESTO: Duration = Duration::from_secs(50);
/// Najdlhšie čakanie na čerstvé počty pre okno Údaje.
const UDAJE: Duration = Duration::from_millis(100);
/// Pri zatvorení programu sa na koniec prehrávania čaká najviac takto dlho.
const UKONCENIE: Duration = Duration::from_secs(2);

pub type Hlas = Box<dyn Fn(Stav) + Send>;

/// Čo pustiť.
pub struct Zadanie {
    pub zdroj: orchidea_prehravanie::prehravac::Zdroj,
    pub povod: Povod,
    pub od_ns: i64,
    pub hlasitost: Hlasitost,
    /// označenie výstupu zvuku; `None` = predvolený
    pub vystup: Option<String>,
    pub orezat: bool,
    pub titulky: TitulkyKZvuku,
    pub na_hdr: bool,
    /// hudba alebo rádio z karty LÝRA
    pub hudba: Option<Hudba>,
}

/// Bežiaci prehrávač; keď zanikne, prehrávanie skončí.
pub trait Hra: Send {
    fn prikaz(&self, p: Povel);
    fn poloha_ns(&self) -> i64;
}

/// Obraz, zvuk a okno počítača.
pub trait System: Send + Sync + 'static {
    fn pusti(&self, z: Zadanie, hlas: Hlas) -> Result<Box<dyn Hra>, String>;
    /// Prehrávač skončil: obraz zmizne a karta sa uvoľní.
    fn zhasni(&self);
    fn umiestni(&self, kde: Kde, za_ms: u32);
    fn tvar(&self, t: Tvar);
    /// Vráti, či okno po zmene naozaj je na celej obrazovke.
    fn cela_obrazovka(&self, ano: bool) -> bool;
    fn vystupy_zvuku(&self) -> Result<Vec<Vystup>, String>;
}

/// Zvukový výstup počítača.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vystup {
    pub id: String,
    pub meno: String,
    pub predvoleny: bool,
}

/// Z odkazu stránky dielo; druhý údaj hovorí, či naň človek ešte čaká.
type Otvor = Box<dyn Fn(String, &dyn Fn() -> bool) -> Result<Dielo, ChybaZdroja> + Send>;

enum Uloha {
    Prehrat {
        poradie: u64,
        co: Json,
        od_ms: Option<u64>,
        v_relacii: bool,
    },
    Zastav(u64),
    Prikaz(Prikaz),
    /// slučka diela s týmto poradím ohlásila stav
    Faza(u64, Faza),
    /// slučka chce vedieť, čo má hrať po skladbe; a skladba, ktorej súbor je už otvorený (`None` = nedá sa)
    TrebaDalsiu(u64),
    Pripravena(u64, Option<Box<Vopred>>),
    /// pripravená skladba s týmto číslom zaznela
    Zaznela(u64, u64),
    ZmenaRadu,
    ZvukHudby(ZvukHudby),
    Koniec(Sender<()>),
}

/// Spoločné pre stránku, vlákno riadenia a vlákno prehrávača.
struct Spolocne {
    ohlasene: Mutex<Ohlasene>,
    /// poradie posledného `prehrat` alebo `zastavit`; čo patrí staršiemu, už neplatí
    poradie: AtomicU64,
    /// dielo, ktorého otváranie môže práve čakať na server
    pozeranie: Mutex<Option<Arc<Pozeranie>>>,
    ovladanie: Arc<OvladanieHudby>,
    vizualizer: Vizualizer,
    udalost: Box<dyn Fn(String) + Send + Sync>,
}

fn zamok<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Spolocne {
    fn plati(&self, poradie: u64) -> bool {
        self.poradie.load(Ordering::SeqCst) == poradie
    }

    /// Zmení, čo stránka vidí, a povie jej to.
    fn zmen(&self, f: impl FnOnce(&mut Ohlasene)) {
        let j = {
            let mut o = zamok(&self.ohlasene);
            f(&mut o);
            self.hra_hudba(&o);
            o.json()
        };
        (self.udalost)(obj(vec![("prehravac", j)]).zapis());
    }

    /// Nová požiadavka človeka: predošlé otváranie nemá na čo čakať.
    fn dalsie(&self) -> u64 {
        let p = self.poradie.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(x) = zamok(&self.pozeranie).as_ref() {
            x.prerus();
        }
        p
    }
}

/// Prehrávač programu.
pub struct Riadic {
    system: Arc<dyn System>,
    posli: Sender<Uloha>,
    spolocne: Arc<Spolocne>,
}

impl Riadic {
    /// `otvor` urobí z odkazu stránky dielo, `udalost` dostane text JSON po každej zmene, `pamat` je súbor so
    /// zvykmi ([`Zvyky`]).
    pub fn spusti(
        system: Arc<dyn System>,
        otvor: Otvor,
        udalost: impl Fn(String) + Send + Sync + 'static,
        pamat: PathBuf,
    ) -> Self {
        let (posli, prijmi) = channel();
        let zvyky = Zvyky::nacitaj(&std::fs::read_to_string(&pamat).unwrap_or_default());
        let spolocne = Arc::new(Spolocne {
            ohlasene: Mutex::new(Ohlasene { zvyky, ..Ohlasene::default() }),
            poradie: AtomicU64::new(0),
            pozeranie: Mutex::default(),
            ovladanie: Arc::default(),
            vizualizer: Vizualizer::default(),
            udalost: Box::new(udalost),
        });
        let v = Vlakno {
            system: system.clone(),
            otvor,
            spolocne: spolocne.clone(),
            posli: posli.clone(),
            film: None,
            pamat,
            neulozene: false,
            pustene: None,
            cislo: 0,
        };
        thread::spawn(move || v.bez(&prijmi));
        Self { system, posli, spolocne }
    }

    /// Príkaz stránky; odpoveď je stav alebo `null`, výsledok príde ako udalosť.
    pub fn prikaz(&self, j: &Json) -> Result<Json, String> {
        let p = Prikaz::citaj(j)?;
        let u = match p {
            Prikaz::Stav => return Ok(zamok(&self.spolocne.ohlasene).json()),
            Prikaz::Udaje => return Ok(self.udaje()),
            Prikaz::Vystupy => return self.vystupy(),
            Prikaz::Prehrat { co, od_ms, v_relacii } => self.prehrat(co, od_ms, v_relacii),
            Prikaz::Dalsi | Prikaz::Predosly => {
                let o = zamok(&self.spolocne.ohlasene);
                let (sused, chyba) = match p {
                    Prikaz::Dalsi => (&o.dalsi, "Ďalší diel nie je."),
                    _ => (&o.predosly, "Predošlý diel nie je."),
                };
                let mut co = sused.as_ref().and_then(|s| rozober(&s.co)).ok_or(chyba)?;
                // Predošlá v rade skladieb ide po chvíli hrania na začiatok tej istej
                let rad = je_rad(&co);
                if let Json::Objekt(v) = &mut co
                    && rad
                {
                    v.push(("poloha_ms".into(), (o.poloha_ns() / 1_000_000).into()));
                }
                drop(o);
                self.prehrat(co, None, false)
            }
            Prikaz::Zastavit => Uloha::Zastav(self.spolocne.dalsie()),
            p => Uloha::Prikaz(p),
        };
        self.posli.send(u).map_err(|_| "program sa práve zatvára")?;
        Ok(Json::Null)
    }

    fn prehrat(&self, co: Json, od_ms: Option<u64>, v_relacii: bool) -> Uloha {
        let poradie = self.spolocne.dalsie();
        // odpoveď na klik je vidieť hneď, aj keď sa predošlé dielo ešte zatvára; čo má hrať z radu, sa ešte len ukáže
        let rad = je_rad(&co);
        self.spolocne.zmen(|o| if rad { o.stav.faza = Faza::Nacitava } else { o.nove(co.clone()) });
        Uloha::Prehrat { poradie, co, od_ms, v_relacii }
    }

    fn vystupy(&self) -> Result<Json, String> {
        let v = self.system.vystupy_zvuku()?.into_iter().map(|v| {
            obj(vec![
                ("id", v.id.as_str().into()),
                ("meno", v.meno.as_str().into()),
                ("predvoleny", v.predvoleny.into()),
            ])
        });
        Ok(obj(vec![("vystupy", Json::Pole(v.collect()))]))
    }

    /// Čerstvé počty: slučka sa ozýva len pri zmene, preto sa jej treba spýtať a chvíľu počkať.
    fn udaje(&self) -> Json {
        let predtym = zamok(&self.spolocne.ohlasene).kedy;
        let _ = self.posli.send(Uloha::Prikaz(Prikaz::Udaje));
        let od = Instant::now();
        loop {
            let o = zamok(&self.spolocne.ohlasene);
            let hra = matches!(o.stav.faza, Faza::Hra | Faza::Pozastavene | Faza::Nacitava);
            if !hra || o.kedy != predtym || od.elapsed() > UDAJE {
                return o.udaje();
            }
            drop(o);
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Prehráva sa niečo? Pozastavený film sa neráta: miesto v ňom je uložené. Pozastavené živé vysielanie áno, po
    /// zavretí by sa k nemu vrátiť nedalo.
    pub fn hra(&self) -> bool {
        let o = zamok(&self.spolocne.ohlasene);
        match o.stav.faza {
            Faza::Hra | Faza::Nacitava => true,
            Faza::Pozastavene => o.zivo(),
            _ => false,
        }
    }

    /// V rade skladieb má po hrajúcej hrať niečo iné ako doteraz.
    pub fn zmena_radu(&self) {
        let _ = self.posli.send(Uloha::ZmenaRadu);
    }

    /// Vyrovnanie hlasitosti a ladenie hudby; platí hneď aj pre ďalšie skladby.
    pub fn zvuk_hudby(&self, vyrovnat: bool, ladenie: bool) {
        let _ = self.posli.send(Uloha::ZvukHudby(ZvukHudby { vyrovnat, ladenie }));
    }

    /// Stránka chce stĺpce vizualizéra (udalosť `vizualizer`), alebo už nie.
    pub fn vizualizer(&self, ano: bool) {
        Vizualizer::chce(&self.spolocne, ano);
    }

    /// Ukončí prehrávanie a uloží miesto; volať pri zatvorení okna.
    pub fn ukonci(&self) {
        self.spolocne.vizualizer.ukonci();
        self.spolocne.dalsie();
        let (tx, rx) = channel();
        if self.posli.send(Uloha::Koniec(tx)).is_ok() {
            let _ = rx.recv_timeout(UKONCENIE);
        }
    }
}

/// Hrajúce dielo. Poradie je dôležité: prehrávač musí skončiť skôr, ako zanikne pozeranie.
struct Film {
    hra: Box<dyn Hra>,
    pozeranie: Arc<Pozeranie>,
    poradie: u64,
    /// čo pustiť po konci a po chybe bez pričinenia stránky
    po_konci: Option<String>,
    po_chybe: Option<String>,
    /// odkaz na skladbu, ktorá príde po tejto, a skladby, ktoré už slučka má
    potom: Option<String>,
    pripravene: Vec<Vopred>,
    faza: Faza,
    /// aspoň raz už bolo niečo vidno alebo počuť
    hralo: bool,
    /// človek sa posunul a nové miesto ešte nie je ohlásené
    posunute: bool,
    ohlasene: Instant,
}

struct Vlakno {
    system: Arc<dyn System>,
    otvor: Otvor,
    spolocne: Arc<Spolocne>,
    posli: Sender<Uloha>,
    film: Option<Film>,
    pamat: PathBuf,
    neulozene: bool,
    /// kedy sa naposledy púšťalo
    pustene: Option<Instant>,
    /// posledné číslo skladby pre slučku
    cislo: u64,
}

impl Vlakno {
    fn bez(mut self, prijmi: &Receiver<Uloha>) {
        let mut odlozena = None;
        loop {
            let u = match odlozena.take() {
                Some(u) => Ok(u),
                None => match self.cakanie() {
                    Some(najviac) => prijmi.recv_timeout(najviac),
                    None => prijmi.recv().map_err(RecvTimeoutError::from),
                },
            };
            match u {
                Ok(Uloha::Prehrat { poradie, co, od_ms, v_relacii }) => {
                    if !self.spolocne.plati(poradie) {
                        continue;
                    }
                    self.skonci();
                    let druh = co.kluc("druh").and_then(Json::text).unwrap_or_default();
                    // stanica obsadí spojenie, titulu z Kinovny server pripraví prúd
                    let na_serveri = matches!(druh.as_str(), "stanica" | "kn_film" | "kn_diel");
                    let prepina = self.pustene.replace(Instant::now()).is_some_and(|p| p.elapsed() < PREPINA);
                    if na_serveri
                        && prepina
                        && let Ok(dalsia) = prijmi.recv_timeout(PREPINANIE)
                    {
                        // prišiel ďalší príkaz; keď to nie je nové dielo, pustí sa toto
                        odlozena = Some(dalsia);
                        if !self.spolocne.plati(poradie) {
                            continue;
                        }
                    }
                    self.pusti(poradie, &co, od_ms, v_relacii);
                }
                Ok(Uloha::Zastav(poradie)) => {
                    self.skonci();
                    // medzitým si už mohol pustiť niečo iné
                    let plati = self.spolocne.plati(poradie);
                    self.spolocne.zmen(if plati { Ohlasene::zastavene } else { Ohlasene::zrus_po_dieli });
                }
                Ok(Uloha::Prikaz(p)) => self.vykonaj(p),
                Ok(Uloha::Faza(poradie, faza)) => self.zmena(poradie, faza),
                Ok(Uloha::TrebaDalsiu(poradie)) => self.priprav_dalsiu(poradie),
                Ok(Uloha::Pripravena(poradie, v)) => self.odovzdaj_dalsiu(poradie, v),
                Ok(Uloha::Zaznela(poradie, cislo)) => self.zaznela(poradie, cislo),
                Ok(Uloha::ZmenaRadu) => self.povel(Povel::DalsiaZnova),
                Ok(Uloha::ZvukHudby(z)) => self.povel(Povel::ZvukHudby(z)),
                Err(RecvTimeoutError::Timeout) => {
                    self.uloz();
                    self.casovac();
                }
                Ok(Uloha::Koniec(hotovo)) => {
                    self.skonci();
                    self.uloz();
                    let _ = hotovo.send(());
                    return;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Kedy má vlákno samo niečo urobiť; `None` = až po príkaze, dovtedy spí.
    fn cakanie(&self) -> Option<Duration> {
        let vypnut = zamok(&self.spolocne.ohlasene).vypnut;
        let casovac = vypnut.and_then(|v| v.zostava(Instant::now())).map(|(_, o)| o);
        casovac.into_iter().chain(self.neulozene.then_some(USTALENIE)).min()
    }

    /// Po každej minúte povie stránke, koľko zostáva; keď čas vyprší, prehrávanie skončí a miesto sa uloží.
    fn casovac(&mut self) {
        let vypnut = zamok(&self.spolocne.ohlasene).vypnut;
        let Some((zostava, _)) = vypnut.and_then(|v| v.zostava(Instant::now())) else { return };
        if zostava > 0 {
            if self.film.is_some() {
                self.spolocne.zmen(|_| ());
            }
            return;
        }
        // čo si človek pustil práve teraz, sa mu už nevypne
        let hra = self.film.as_ref().is_some_and(|f| self.spolocne.plati(f.poradie));
        if hra {
            self.skonci();
        }
        self.spolocne.zmen(|o| {
            o.vypnut = None;
            if hra {
                o.nic();
            }
        });
    }

    fn uloz(&mut self) {
        if std::mem::take(&mut self.neulozene) {
            let zapis = zamok(&self.spolocne.ohlasene).zvyky.zapis();
            let _ = std::fs::write(&self.pamat, zapis);
        }
    }

    fn pusti(&mut self, poradie: u64, co: &Json, od_ms: Option<u64>, v_relacii: bool) {
        let zlyhalo = |s: &Spolocne, e: ChybaZdroja| {
            if !s.plati(poradie) {
                return;
            }
            if e.text.is_empty() {
                // rad skladieb sa skončil, nie je to chyba
                s.zmen(|o| {
                    if o.stav.faza == Faza::Nacitava {
                        o.prijmi(Stav { faza: Faza::Skoncene, ..Stav::default() });
                    }
                });
            } else {
                let stav = Stav { faza: Faza::Chyba(e.text), da_sa_znova: e.znova, ..Stav::default() };
                s.zmen(|o| o.prijmi(stav));
            }
        };
        let d = match (self.otvor)(co.zapis(), &|| self.spolocne.plati(poradie)) {
            Ok(d) => d,
            Err(e) => return zlyhalo(&self.spolocne, e),
        };
        let skutocne = d.co.as_deref().and_then(rozober);
        let cast = d.pozeranie.co.cast_ms;
        let pred = cast.filter(|_| v_relacii).map_or(0, |c| c.0);
        let pozeranie = Arc::new(d.pozeranie);
        *zamok(&self.spolocne.pozeranie) = Some(pozeranie.clone());
        let titulky = titulky_same(d.jazyky.clone(), d.titulky);
        let subor = match &d.zdroj {
            Zdroj::Subor(cesta) => Some((cesta.clone(), hudba::PRED_ZACIATKOM)),
            _ => None,
        };
        let (zdroj, povod) = zdroj(d.zdroj, d.jazyky);
        let (hudba, zdroj) = match &d.hudba {
            Some(h) => {
                let (h, z) = self.hudba(h, zdroj, subor);
                (Some(h), z)
            }
            None => (None, zdroj),
        };
        let (potom, ton_a) = d.hudba.map_or((None, None), |h| (h.potom, Some(h.ton_a)));
        self.spolocne.zmen(|o| {
            if let Some(co) = skutocne {
                o.nove(co);
            }
            (o.nazov, o.podnazov, o.povod) = (d.nazov, d.podnazov, povod);
            (o.predosly, o.dalsi) = (d.predosly, d.dalsi);
            o.cast_ms = cast;
            (o.uvod, o.zaver) = (d.uvod, d.zaver);
        });
        let (s, posli) = (self.spolocne.clone(), self.posli.clone());
        let hlas = move |stav: Stav| {
            if !s.plati(poradie) {
                return;
            }
            let (faza, dielo, ziadost, ton) =
                (stav.faza.clone(), stav.dielo, stav.ziadost_dalsej, stav.ton_a);
            let mut predtym = (0, 0, None);
            // názov, dĺžka aj poloha ďalšej skladby idú stránke v jednej udalosti
            s.zmen(|o| {
                predtym = (o.stav.dielo, o.stav.ziadost_dalsej, o.stav.ton_a);
                if dielo > predtym.0 {
                    o.zaznela(dielo);
                }
                o.prijmi(stav);
            });
            if predtym.0 > 0 && dielo > predtym.0 {
                let _ = posli.send(Uloha::Zaznela(poradie, dielo));
            }
            if ziadost > predtym.1 {
                let _ = posli.send(Uloha::TrebaDalsiu(poradie));
            }
            if let Some(h) = ton_a.as_ref().filter(|_| ton != predtym.2) {
                h.povedz(ton);
            }
            let _ = posli.send(Uloha::Faza(poradie, faza));
        };
        let od_ms = od_ms.map_or(d.od_ms, |m| m.saturating_add(pred)).min(i64::MAX as u64 / 1_000_000) as i64;
        let od_ns = if povod == Povod::Zive { 0 } else { od_ms * 1_000_000 };
        self.system.tvar(Tvar::Povodny);
        let Zvyky { vystup, orezat, .. } = zamok(&self.spolocne.ohlasene).zvyky.clone();
        let hlasitost = self.hlasitost();
        let na_hdr = d.na_hdr;
        let z = Zadanie { zdroj, povod, od_ns, hlasitost, vystup, orezat, titulky, na_hdr, hudba };
        match self.system.pusti(z, Box::new(hlas)) {
            Ok(hra) => {
                self.film = Some(Film {
                    hra,
                    pozeranie,
                    poradie,
                    po_konci: d.po_konci,
                    po_chybe: d.po_chybe,
                    potom,
                    pripravene: Vec::new(),
                    faza: Faza::Nacitava,
                    hralo: false,
                    posunute: false,
                    ohlasene: Instant::now(),
                });
            }
            Err(e) => {
                *zamok(&self.spolocne.pozeranie) = None;
                self.system.zhasni();
                zlyhalo(&self.spolocne, ChybaZdroja { text: e, znova: true });
            }
        }
    }

    /// Ukončí hrajúce dielo a uloží jeho miesto.
    fn skonci(&mut self) {
        let Some(f) = self.film.take() else { return };
        if f.hralo {
            f.miesto(&self.spolocne, Chvila::Stoji);
        }
        // slučka môže práve čakať na server a jej koniec by čakal tiež
        f.pozeranie.prerus();
        *zamok(&self.spolocne.pozeranie) = None;
        drop(f);
        self.system.zhasni();
    }

    fn zmena(&mut self, poradie: u64, faza: Faza) {
        let Some(f) = self.film.as_mut().filter(|f| f.poradie == poradie) else { return };
        let predtym = std::mem::replace(&mut f.faza, faza);
        match f.faza {
            Faza::Hra => {
                if !std::mem::replace(&mut f.hralo, true) {
                    f.ohlasene = Instant::now();
                } else if std::mem::take(&mut f.posunute) {
                    f.ohlas(&self.spolocne, Chvila::Posun);
                } else if f.ohlasene.elapsed() >= MIESTO {
                    f.ohlas(&self.spolocne, Chvila::Hra);
                }
            }
            Faza::Pozastavene if predtym != Faza::Pozastavene || f.posunute => {
                (f.hralo, f.posunute) = (true, false);
                f.ohlas(&self.spolocne, Chvila::Stoji);
            }
            // spojenie, zvuk aj karta sa uvoľnia; stránka vidí posledný stav ďalej
            Faza::Skoncene | Faza::Chyba(_) => {
                let dalej = if f.faza == Faza::Skoncene { f.po_konci.take() } else { f.po_chybe.take() };
                self.skonci();
                self.pokracuj(poradie, dalej.as_deref().and_then(rozober));
            }
            _ => {}
        }
    }

    /// Po skladbe z radu pustí ďalšiu, aj keď je stránka skrytá. Nie, keď si človek medzitým vybral niečo iné alebo chcel
    /// po tomto diele skončiť.
    fn pokracuj(&mut self, poradie: u64, co: Option<Json>) {
        let Some(co) = co else { return };
        if zamok(&self.spolocne.ohlasene).vypnut == Some(Vypnut::PoDieli) {
            return;
        }
        let p = &self.spolocne.poradie;
        if p.compare_exchange(poradie, poradie + 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            self.pusti(poradie + 1, &co, None, false);
        }
    }

    fn hlasitost(&self) -> Hlasitost {
        let z = &zamok(&self.spolocne.ohlasene).zvyky;
        let h = Hlasitost::z_posuvnika(z.hlasitost, z.vyrovnat);
        if z.stlmene { Hlasitost { zisk: 0.0, ..h } } else { h }
    }

    fn povel(&self, p: Povel) {
        if let Some(f) = &self.film {
            f.hra.prikaz(p);
        }
    }

    fn vykonaj(&mut self, p: Prikaz) {
        match p {
            Prikaz::Udaje => self.povel(Povel::Stav),
            // vybavené už pri príchode
            Prikaz::Stav
            | Prikaz::Vystupy
            | Prikaz::Prehrat { .. }
            | Prikaz::Zastavit
            | Prikaz::Dalsi
            | Prikaz::Predosly => {}
            Prikaz::VypnutO(kedy) => {
                let v = kedy.map(|k| match k {
                    Casovac::Za(o) => Vypnut::O(Instant::now() + o),
                    Casovac::PoDieli => Vypnut::PoDieli,
                });
                self.spolocne.zmen(|o| o.vypnut = v);
                self.casovac_hudby();
            }
            Prikaz::Pozastav(ano) if self.film.is_some() => self.povel(Povel::Pozastav(ano)),
            Prikaz::Pozastav(ano) => {
                if !ano {
                    self.znova(None);
                }
            }
            Prikaz::PosunNa(na) => self.posun(na, Povel::Posun(na * 1_000_000)),
            Prikaz::PosunO(o) => {
                let na = zamok(&self.spolocne.ohlasene).poloha_ns() / 1_000_000 + o;
                self.posun(na, Povel::PosunO(o * 1_000_000));
            }
            Prikaz::Krok(o) => {
                let koniec = zamok(&self.spolocne.ohlasene).stav.trvanie_ns;
                if let Some(k) = koniec.filter(|_| o < 0) {
                    self.otvor_subor(k / 1_000_000);
                }
                self.povel(Povel::Krok(o));
            }
            Prikaz::Usek(od, po) => {
                self.otvor_subor(od);
                self.povel(Povel::Usek(od * 1_000_000, po * 1_000_000));
            }
            Prikaz::Nazivo => self.povel(Povel::Nazivo),
            Prikaz::Stopa(Druh::Zvuk, Some(i)) => self.povel(Povel::Zvuk(i)),
            Prikaz::Stopa(Druh::Zvuk, None) => {}
            Prikaz::Stopa(Druh::Titulky, i) => {
                // titulky mimo súboru sa sťahujú, až keď ich človek chce
                if let (Some(f), Some(i)) = (&self.film, i) {
                    f.pozeranie.titulky(i);
                }
                self.povel(Povel::Titulky(i));
            }
            Prikaz::PosunStopy(Druh::Zvuk, o) => self.povel(Povel::PosunZvuku(o * 1_000_000)),
            Prikaz::PosunStopy(Druh::Titulky, o) => self.povel(Povel::PosunTitulkov(o * 1_000_000)),
            Prikaz::Hlasitost(h) => self.zvuk(|z| (z.hlasitost, z.stlmene) = (h, false)),
            Prikaz::Stlmit(ano) => self.zvuk(|z| z.stlmene = ano),
            Prikaz::Vyrovnanie(ano) => self.zvuk(|z| z.vyrovnat = ano),
            Prikaz::Orezanie(ano) => {
                self.zvyk(|z| z.orezat = ano);
                self.povel(Povel::Orezat(ano));
            }
            Prikaz::Vystup(id) => {
                self.zvyk(|z| z.vystup.clone_from(&id));
                self.povel(Povel::Vystup(id));
            }
            Prikaz::Plocha { kde, za_ms } => self.system.umiestni(kde, za_ms),
            Prikaz::CelaObrazovka(ano) => {
                let ano = self.system.cela_obrazovka(ano);
                self.spolocne.zmen(|o| o.cela_obrazovka = ano);
            }
            Prikaz::Pomer(p) => self.pomer(p),
        }
    }

    fn pomer(&self, p: Pomer) {
        self.system.tvar(p.tvar());
        self.spolocne.zmen(|o| o.pomer = p);
    }

    fn zvyk(&mut self, f: impl FnOnce(&mut Zvyky)) {
        self.spolocne.zmen(|o| f(&mut o.zvyky));
        self.neulozene = true;
    }

    fn zvuk(&mut self, f: impl FnOnce(&mut Zvyky)) {
        self.zvyk(f);
        self.povel(Povel::Hlasitost(self.hlasitost()));
    }

    fn posun(&mut self, na_ms: i64, p: Povel) {
        match &mut self.film {
            Some(f) => {
                f.posunute = true;
                f.hra.prikaz(p);
            }
            None => self.znova(Some(na_ms.max(0).unsigned_abs())),
        }
    }

    /// Po konci je dielo zavreté. Pre strih sa súbor otvorí znova, adresa zo siete nie.
    fn otvor_subor(&mut self, na_ms: i64) {
        if self.film.is_none() && zamok(&self.spolocne.ohlasene).povod == Povod::Subor {
            self.znova(Some(na_ms.max(0).unsigned_abs()));
        }
    }

    /// Skončené alebo pokazené dielo ešte raz; `None` = po konci od začiatku, po chybe od miesta, kde sa skončilo.
    fn znova(&mut self, na_ms: Option<u64>) {
        let (co, od_ms) = {
            let o = zamok(&self.spolocne.ohlasene);
            let od = if o.stav.faza == Faza::Skoncene { Some(0) } else { None };
            (o.co.clone(), na_ms.or(od))
        };
        let Some(co) = co else { return };
        let poradie = self.spolocne.dalsie();
        self.spolocne.zmen(|o| o.nove(co.clone()));
        self.pusti(poradie, &co, od_ms, false);
    }
}

impl Film {
    fn ohlas(&mut self, s: &Spolocne, chvila: Chvila) {
        self.ohlasene = Instant::now();
        self.miesto(s, chvila);
    }

    fn miesto(&self, s: &Spolocne, chvila: Chvila) {
        let trvanie = zamok(&s.ohlasene).stav.trvanie_ns;
        let poloha = match (&self.faza, trvanie) {
            (Faza::Skoncene, Some(t)) => t,
            _ => self.hra.poloha_ns(),
        };
        let ms = |ns: i64| (ns.max(0) / 1_000_000).unsigned_abs();
        self.pozeranie.miesto(ms(poloha), trvanie.map(ms), chvila);
    }
}

/// Odkaz na krok v rade skladieb; čo hrá, povie motor až pri otvorení.
fn je_rad(co: &Json) -> bool {
    co.kluc("druh").and_then(Json::text).as_deref() == Some("rad")
}

fn rozober(co: &str) -> Option<Json> {
    json::rozober(co.as_bytes()).ok()
}

fn chyba(e: ChybaZdroja) -> NejdeOtvorit {
    NejdeOtvorit { text: e.text, znova: e.znova }
}

fn titulky_same(jazyky: Vec<String>, kedy: KedyTitulky) -> TitulkyKZvuku {
    Box::new(move |stopy, zvuk| titulky_k_zvuku(stopy, zvuk, &jazyky, kedy, |s| popis(s).map(|p| p.1)))
}

/// Zdroj programu pre slučku prehrávača.
fn zdroj(z: Zdroj, jazyky: Vec<String>) -> (orchidea_prehravanie::prehravac::Zdroj, Povod) {
    match z {
        Zdroj::Subor(cesta) => {
            let otvor = move |_: Option<usize>| {
                let chyba = |_| {
                    NejdeOtvorit::from("Súbor sa nedá otvoriť. Možno je poškodený alebo ho niekto presunul.")
                };
                let z = SuborovyZdroj::otvor(&cesta).map_err(chyba)?;
                Ok(uprednostni(
                    kontajner::otvor(Dopredu::novy(z), Limity::default()).map_err(chyba)?,
                    &jazyky,
                ))
            };
            (Box::new(otvor), Povod::Subor)
        }
        Zdroj::Siet(o) => (Box::new(move |i| o(i).map_err(chyba)), Povod::Siet),
        Zdroj::Zive(o) => (Box::new(move |i| o(i).map_err(chyba)), Povod::Zive),
    }
}

#[cfg(test)]
#[path = "skusky.rs"]
mod skusky;
#[cfg(test)]
#[path = "skusky_hudby.rs"]
mod skusky_hudby;
