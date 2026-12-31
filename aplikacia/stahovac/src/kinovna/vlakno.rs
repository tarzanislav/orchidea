//! **Vlákno Kinovny:** jediný klient servera v programe. Povely vybavuje po jednom, najprv to, na čo človek čaká; keď
//! nič nečaká, urobí najviac jeden krok zoznamu titulov a inak spí.

use super::karta::{Co, POZRETE_OD, Udaj, Znacka};
use super::obrazky::{Obrazky, Pristup};
use super::pamat::{self, Pamat};
use super::plany::{Kto, Rozostup};
use super::strazca::{PrenosSoStrazcom, Strazca};
use super::{SUBOR, Spolocne, StavKinovny, meno_servera};
use crate::prehravanie::ChybaZdroja;
use crate::tajne::UloziskoTajnych;
use lyra_s3::klient::{Prenos, PrenosSiete};
use lyra_s3::typy::{rozober_detail, rozober_deti, rozober_domov, rozober_json, tokeny_json, tokeny_z_json};
use lyra_s3::{
    Chyba, DruhPolozky, DruhZoznamuServera, Klient, KrokTitulov, Plan, PlanZiadost, Priebeh, StavParovania,
    TitulkyPlanu, Tokeny, UdajePouzivatela, UlozenieTokenov, ZapnuteTituly, ZoznamTitulov,
};
use orchidea_siet::x509::Overenie;
use orchidea_tvprogram::{DruhTitulu, Titul};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const TAJNA_ADRESA: &str = "adresa-kinovna";
pub const TAJNY_TOKEN: &str = "token-kinovna";
/// Šírky náhľadov, ktoré server ponúka.
const SUBOR_SIROK: &str = "kinovna-sirky.txt";
const SIRKY_PLATIA_S: i64 = 30 * 86_400;
/// Meno zariadenia, ktoré divák uvidí na serveri pri potvrdení kódu.
const MENO_ZARIADENIA: &str = "ORCHIDEA (Windows)";
/// Klient sa po hodine vytvorí nanovo (platnosť certifikátov sa posudzuje podľa času vzniku).
const OBNOVA_KLIENTA: Duration = Duration::from_secs(3600);
/// Počas prvého načítania sa tituly ukážu po toľkých stranách.
const UKAZAT_PO: u32 = 5;
/// Zmenené údaje diváka (nie nové tituly) sa so zoznamom zapíšu najskôr po tomto čase.
const ULOZIT_UDAJE_PO: Duration = Duration::from_secs(300);
/// Hlásenie miesta, ktoré pre sieť neprešlo, sa skúsi znova; potom sa vzdá.
const PRIEBEH_ZNOVA: [Duration; 3] =
    [Duration::from_secs(3), Duration::from_secs(10), Duration::from_secs(30)];
/// Kým odstup po chybe trvá najviac toľkoto, pustenie filmu naň počká; dlhší sa človeku povie.
const PLAN_POCKA: Duration = Duration::from_secs(10);
/// Najdlhší spánok: keď sa medzitým opravia hodiny počítača, plán obnovy zoznamu sa prepočíta.
const NAJDLHSI_SPANOK: Duration = Duration::from_secs(6 * 3600);
/// Poistka: vlákno sa samo nezobudí častejšie, ani keby sa kvôli chybe budilo dookola.
const NAJKRATSI_SPANOK: Duration = Duration::from_millis(50);

/// Plán prehrávania s úplnými adresami; do výpisu nikdy.
pub struct Prehratelne {
    pub plan: Plan,
    pub adresa: String,
    /// titulky, ktoré server dá ako súbor
    pub titulky: Vec<(TitulkyPlanu, String)>,
    /// názov a podnázov titulu, ktorý program dovtedy nepoznal
    pub nazvy: Option<(String, Option<String>)>,
}

impl std::fmt::Debug for Prehratelne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Prehratelne({}, titulkov {})", self.plan.metoda.text(), self.titulky.len())
    }
}

/// Odkiaľ odpoveď je.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Odkial {
    Server,
    Disk,
    /// uložená odpoveď, ktorej platnosť prešla; po nej príde nová zo servera
    StaryDisk,
}

impl Odkial {
    fn zapis<T>(self, u: &mut Udaj<T>, hodnota: T, kedy: i64) {
        match self {
            Odkial::StaryDisk => u.stara(hodnota, kedy),
            _ => u.prisla(hodnota, kedy),
        }
    }
}

/// Zmena vlastného zoznamu na serveri.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpravaZoznamu {
    Novy(String),
    Premenuj(String, String),
    Zmaz(String),
    /// zoznam, titul, pridať alebo odobrať
    Titul(String, String, bool),
    Poradie(String, Vec<String>),
}

pub enum Povel {
    Sparuj(String),
    ZrusParovanie,
    Odhlas,
    Zapnute(ZapnuteTituly),
    /// človek otvoril kartu Kinovne: treba filmy aj seriály, nielen to, čo majú značky
    Karta,
    /// čo, koľko sekúnd odpoveď platí a či ju človek chce nanovo
    Nacitaj(Co, i64, bool),
    /// obrázky potrebujú token; `true` = doterajší server odmietol
    Pristup(bool),
    Oznac {
        id: String,
        co: Znacka,
        ano: bool,
        predtym: Option<UdajePouzivatela>,
    },
    Zoznam(UpravaZoznamu),
    Plan(Box<PlanZiadost>, Kto),
    Priebeh(Box<Priebeh>),
    /// server prestane prúd pripravovať
    KoniecPrudu(String),
    Koniec,
}

impl Povel {
    fn poradie(&self) -> u8 {
        match self {
            Povel::Plan(..) => 1,
            Povel::Priebeh(_) | Povel::KoniecPrudu(_) => 2,
            Povel::Oznac { .. } | Povel::Zoznam(_) => 3,
            Povel::Nacitaj(..) => 4,
            Povel::Pristup(_) => 5,
            _ => 0,
        }
    }
}

/// Sieť k serveru, pri `https://` s overením.
pub(super) fn prenos(adresa: &str) -> Box<dyn Prenos + Send> {
    let overenie = adresa.starts_with("https://").then(|| {
        Box::new(Overenie::mozilla(crate::system::teraz()).0)
            as Box<dyn orchidea_siet::tls::Overovac + Send + Sync>
    });
    let mut p = PrenosSiete::novy(overenie);
    // na pomalý server sa radšej skúsi znova, než by okno dlho čakalo
    p.necinnost = Duration::from_secs(20);
    Box::new(p)
}

/// Čo sa stalo, slovami pre človeka.
pub(super) fn text_chyby(e: &Chyba) -> String {
    if let Chyba::Odlozene(d) = e {
        return match d.as_secs().div_ceil(60) {
            0..=2 => "Server Kinovny teraz nestíha. Skús to o chvíľu znova.".into(),
            min @ 3..=60 => format!("Server Kinovny teraz nestíha. Znova to pôjde približne o {min} min."),
            min => {
                let h = min.div_ceil(60);
                format!("Na server Kinovny išlo dnes priveľa otázok. Znova to pôjde približne o {h} h.")
            }
        };
    }
    match (e, e.stav()) {
        (Chyba::Siet { .. }, _) => "Server Kinovny teraz neodpovedá. Skontroluj internet a skús to znova.",
        (_, Some(429 | 503)) => "Server Kinovny má teraz veľa práce. Skús to o chvíľu znova.",
        (_, Some(404 | 410)) => "Na serveri Kinovny to už nie je.",
        (_, Some(403)) => "Server Kinovny to nedovolil.",
        (Chyba::Nesparovane | Chyba::Odhlasene(_), _) => ODHLASENE,
        _ => "Server Kinovny odpovedal chybou. Skús to neskôr.",
    }
    .into()
}

const ODHLASENE: &str = "Server Kinovny program odhlásil. Spáruj ho znova.";

/// Tokeny zariadenia v tajných údajoch programu.
pub(super) struct TajneTokeny(pub PathBuf, pub UloziskoTajnych);

impl UlozenieTokenov for TajneTokeny {
    fn nacitaj(&mut self) -> io::Result<Option<Tokeny>> {
        Ok((self.1.nacitaj)(&self.0, TAJNY_TOKEN)
            .and_then(|t| rozober_json(t.as_bytes()).ok())
            .and_then(|j| tokeny_z_json(&j)))
    }

    fn uloz(&mut self, t: &Tokeny) -> io::Result<()> {
        (self.1.uloz)(&self.0, TAJNY_TOKEN, &tokeny_json(t).zapis())
    }

    fn zmaz(&mut self) -> io::Result<()> {
        (self.1.zmaz)(&self.0, TAJNY_TOKEN)
    }
}

struct Cakanie {
    klient: Klient,
    adresa: String,
    p: lyra_s3::Parovanie,
    dalsia: Instant,
    dokedy: Instant,
}

pub(super) struct Vlakno {
    pub priecinok: PathBuf,
    pub tajne: UloziskoTajnych,
    pub zapnute: ZapnuteTituly,
    pub zobud: Arc<dyn Fn() + Send + Sync>,
    pub spolocne: Arc<Mutex<Spolocne>>,
    pub strazca: Arc<Strazca>,
    pub obrazky: Arc<Obrazky>,
    pub pamat: Pamat,
    /// adresa spárovaného servera
    adresa: Option<String>,
    klient: Option<(Klient, Instant)>,
    zoznam: ZoznamTitulov,
    parovanie: Option<Cakanie>,
    /// strany prvého načítania od posledného ukázania titulov
    stran: u32,
    /// karta bola v tomto behu otvorená
    karta: bool,
    povely: VecDeque<Povel>,
    /// údaje diváka, ktoré ešte nie sú v zozname, a odkedy čakajú na zápis
    nove_udaje: HashMap<String, UdajePouzivatela>,
    neulozene: Option<Instant>,
    /// značka posledného prehľadu: nezmenený server neposiela znova
    etag: Option<String>,
    plany: Rozostup,
    /// hlásenia miesta, ktoré pre sieť neprešli: koľký ďalší pokus a kedy
    odlozene: Vec<(Box<Priebeh>, usize, Instant)>,
    koniec: bool,
}

impl Vlakno {
    #[allow(clippy::too_many_arguments)]
    pub fn nove(
        priecinok: PathBuf,
        tajne: UloziskoTajnych,
        zapnute: ZapnuteTituly,
        zobud: Arc<dyn Fn() + Send + Sync>,
        spolocne: Arc<Mutex<Spolocne>>,
        strazca: Arc<Strazca>,
        obrazky: Arc<Obrazky>,
    ) -> Vlakno {
        let pamat = Pamat::nova(&priecinok.join("pamat"));
        let mut v = Vlakno {
            priecinok,
            tajne,
            zapnute,
            zobud,
            spolocne,
            strazca,
            obrazky,
            pamat,
            adresa: None,
            klient: None,
            zoznam: ZoznamTitulov::novy(""),
            parovanie: None,
            stran: 0,
            karta: false,
            povely: VecDeque::new(),
            nove_udaje: HashMap::new(),
            neulozene: None,
            etag: None,
            plany: Rozostup::default(),
            odlozene: Vec::new(),
            koniec: false,
        };
        v.nacitaj();
        v
    }

    fn subor(&self) -> PathBuf {
        self.priecinok.join("pamat").join(SUBOR)
    }

    fn zmen<R>(&self, f: impl FnOnce(&mut Spolocne) -> R) -> R {
        let r = {
            let mut s = self.spolocne.lock().unwrap_or_else(PoisonError::into_inner);
            s.zmena = true;
            f(&mut s)
        };
        (self.zobud)();
        r
    }

    fn citaj<R>(&self, f: impl FnOnce(&Spolocne) -> R) -> R {
        f(&self.spolocne.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Rozpracovaný zápis zoznamu; po páde programu môže ostať na disku.
    fn novy_subor(&self) -> PathBuf {
        self.subor().with_extension("nove")
    }

    /// Stav po štarte programu (bez siete).
    fn nacitaj(&mut self) {
        let _ = std::fs::remove_file(self.novy_subor());
        let nacitaj = |m| (self.tajne.nacitaj)(&self.priecinok, m);
        if let (Some(a), Some(_)) = (nacitaj(TAJNA_ADRESA), nacitaj(TAJNY_TOKEN)) {
            let odtlacok = lyra_s3::tituly::odtlacok_servera(&a);
            self.zoznam = std::fs::read_to_string(self.subor())
                .ok()
                .and_then(|t| ZoznamTitulov::z_textu(&t, &odtlacok))
                .unwrap_or_else(|| ZoznamTitulov::novy(&odtlacok));
            self.zoznam.oprav_hodiny(crate::system::teraz());
            self.adresa = Some(a);
        }
        self.ukaz(None);
    }

    fn sledovane(&self) -> ZapnuteTituly {
        ZapnuteTituly { filmy: self.zapnute.filmy || self.karta, serialy: self.zapnute.serialy || self.karta }
    }

    /// Nový stav pre riadenie aj s titulmi.
    fn ukaz(&mut self, sprava: Option<String>) {
        self.stran = 0;
        self.zapracuj_udaje();
        let titul = |t: &lyra_s3::TitulServera| Titul {
            druh: if t.serial { DruhTitulu::Serial } else { DruhTitulu::Film },
            cislo: 0,
            nazov: t.nazov.clone(),
            povodny: t.povodny.clone().unwrap_or_default(),
            rok: t.rok.and_then(|r| i32::try_from(r).ok()),
            tmdb: t.tmdb,
            imdb: t.imdb.clone(),
            hodnotenie: None,
            dlzka: None,
            opis: None,
        };
        let tituly: Vec<Titul> =
            [false, true].iter().flat_map(|&s| self.zoznam.tituly(s).iter().map(titul)).collect();
        let (filmov, serialov) = (self.zoznam.pocet(false), self.zoznam.pocet(true));
        let nacitava = self.adresa.is_some() && self.zoznam.nacitava(self.sledovane());
        let server = self.adresa.as_deref().map(meno_servera);
        let sparovana = self.adresa.is_some();
        let karta = [false, true].map(|s| Arc::new(self.zoznam.tituly(s).to_vec()));
        self.zmen(|s| {
            s.karta.nastav_tituly(karta);
            s.stav = StavKinovny {
                server,
                sparovana,
                kod: s.stav.kod.take(),
                kod_do: s.stav.kod_do,
                sprava,
                nacitava,
                filmov,
                serialov,
                tituly: Arc::new(tituly),
                verzia: s.stav.verzia + 1,
            }
        });
    }

    fn zapracuj_udaje(&mut self) {
        if self.nove_udaje.is_empty() {
            return;
        }
        let mut nove = std::mem::take(&mut self.nove_udaje);
        self.zoznam.zmen(&mut |t| {
            if let Some(u) = nove.remove(&t.id) {
                t.pouzivatel = u;
            }
        });
        self.neulozene.get_or_insert_with(Instant::now);
    }

    fn uloz_zoznam(&mut self, koniec: bool) {
        if self.adresa.is_none() {
            // po odpojení nie je čo ukladať; nezapísané údaje by vlákno budili dookola
            self.nove_udaje.clear();
            self.neulozene = None;
            return;
        }
        self.zapracuj_udaje();
        let udaje = self.neulozene.is_some_and(|od| koniec || od.elapsed() >= ULOZIT_UDAJE_PO);
        if !(self.zoznam.treba_ulozit() || udaje) {
            return;
        }
        self.neulozene = None;
        let (c, nove) = (self.subor(), self.novy_subor());
        let _ = c.parent().map(std::fs::create_dir_all);
        // bez miesta na disku ostane starý súbor, program ide ďalej z pamäte
        let _ = std::fs::write(&nove, self.zoznam.text()).and_then(|()| std::fs::rename(&nove, &c));
    }

    fn novy_klient(&self, adresa: &str) -> Result<Klient, Chyba> {
        let prenos = PrenosSoStrazcom { vnutro: prenos(adresa), strazca: self.strazca.clone() };
        Klient::novy(adresa, Box::new(prenos), Box::new(TajneTokeny(self.priecinok.clone(), self.tajne)))
    }

    /// Klient spárovaného servera.
    fn klient(&mut self) -> Result<&mut Klient, Chyba> {
        let adresa = self.adresa.clone().ok_or(Chyba::Nesparovane)?;
        if self.klient.as_ref().is_none_or(|(_, od)| od.elapsed() >= OBNOVA_KLIENTA) {
            self.klient = Some((self.novy_klient(&adresa)?, Instant::now()));
        }
        self.klient.as_mut().map(|k| &mut k.0).ok_or(Chyba::Nesparovane)
    }

    /// Požiadavka na spárovaný server. Keď program odhlásil, zabudne ho.
    fn server<R>(&mut self, f: impl FnOnce(&mut Klient) -> Result<R, Chyba>) -> Result<R, Chyba> {
        let r = self.klient().and_then(f);
        if matches!(r, Err(Chyba::Nesparovane | Chyba::Odhlasene(_))) && self.adresa.is_some() {
            self.zabudni(Some(ODHLASENE.into()));
        }
        r
    }

    // ---------------------------------------------------------------------------------- slučka

    fn budenie(&self) -> Option<Duration> {
        let teraz = Instant::now();
        let parovanie = self.parovanie.as_ref().map(|c| c.dalsia.saturating_duration_since(teraz));
        let zoznam = (self.adresa.as_ref())
            .filter(|_| self.parovanie.is_none())
            .and_then(|_| self.zoznam.budenie(crate::system::teraz(), self.sledovane()))
            .map(|d| d.min(NAJDLHSI_SPANOK));
        let odlozene = self.odlozene.iter().map(|x| x.2.saturating_duration_since(teraz));
        let ulozit = self.neulozene.map(|od| ULOZIT_UDAJE_PO.saturating_sub(od.elapsed()));
        let plany = self.povely.iter().filter_map(|p| match p {
            Povel::Plan(z, _) => Some(self.plany.za(z, teraz)),
            _ => None,
        });
        parovanie.into_iter().chain(zoznam).chain(odlozene).chain(ulozit).chain(plany).min()
    }

    pub fn bez(mut self, prijmi: &Receiver<Povel>) {
        loop {
            while let Ok(p) = prijmi.try_recv() {
                self.zarad(p);
            }
            if let Some(p) = self.dalsi_povel() {
                self.vybav(p);
                continue;
            }
            if self.koniec {
                break;
            }
            let povel = match self.budenie() {
                Some(d) => prijmi.recv_timeout(d.max(NAJKRATSI_SPANOK)),
                None => prijmi.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match povel {
                Ok(p) => self.zarad(p),
                Err(RecvTimeoutError::Timeout) => self.samo(),
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.prehlad_je_stary();
        self.uloz_zoznam(true);
        self.strazca.uloz(true);
    }

    fn zarad(&mut self, p: Povel) {
        match &p {
            Povel::Koniec => {
                self.koniec = true;
                // miesto vo filme sa ešte pošle, na ostatné už nikto nečaká
                self.povely.retain(|p| matches!(p, Povel::Priebeh(_) | Povel::KoniecPrudu(_)));
                return;
            }
            // staršie miesto toho istého titulu, ktoré ešte neodišlo, už netreba
            Povel::Priebeh(n) => {
                let start = lyra_s3::UdalostPriebehu::Start;
                self.povely.retain(
                    |p| !matches!(p, Povel::Priebeh(s) if s.polozka == n.polozka && s.udalost != start),
                );
            }
            Povel::Pristup(false) if self.povely.iter().any(|p| matches!(p, Povel::Pristup(_))) => return,
            _ => {}
        }
        self.povely.push_back(p);
    }

    fn dalsi_povel(&mut self) -> Option<Povel> {
        // človek medzitým klikol inam: plán, ktorý ešte neodišiel, už netreba
        self.povely.retain(|p| !matches!(p, Povel::Plan(_, kto) if !kto.este_caka()));
        let teraz = Instant::now();
        let smie = |p: &Povel| !matches!(p, Povel::Plan(z, _) if !self.plany.za(z, teraz).is_zero());
        let povely = self.povely.iter().enumerate().filter(|(_, p)| smie(p));
        let i = povely.min_by_key(|(i, p)| (p.poradie(), *i))?.0;
        // plán má poznať miesto, kde ten istý titul pred chvíľou skončil
        let skor = match &self.povely[i] {
            Povel::Plan(z, _) => {
                let mut pred = self.povely.iter().take(i);
                pred.position(|p| matches!(p, Povel::Priebeh(p) if p.polozka == z.polozka))
            }
            _ => None,
        };
        self.povely.remove(skor.unwrap_or(i))
    }

    /// Čo je na rade bez povelu: párovanie, hlásenie miesta znova, krok zoznamu, zápis.
    fn samo(&mut self) {
        if self.parovanie.as_ref().is_some_and(|c| c.dalsia <= Instant::now()) {
            return self.over_parovanie();
        }
        if let Some(i) = self.odlozene.iter().position(|x| x.2 <= Instant::now()) {
            let (p, pokus, _) = self.odlozene.remove(i);
            return self.priebeh(p, pokus);
        }
        self.krok();
        self.uloz_zoznam(false);
    }

    fn vybav(&mut self, p: Povel) {
        match p {
            Povel::Sparuj(a) => self.zacni_parovanie(a),
            Povel::ZrusParovanie => self.koniec_parovania(None),
            Povel::Odhlas => self.odhlas(),
            Povel::Zapnute(z) => {
                self.zapnute = z;
                self.ukaz(None);
            }
            Povel::Karta => {
                if !std::mem::replace(&mut self.karta, true) {
                    let nacitava = self.adresa.is_some() && self.zoznam.nacitava(self.sledovane());
                    self.zmen(|s| s.stav.nacitava = nacitava);
                }
            }
            Povel::Nacitaj(co, plati_s, znova) => self.nacitaj_udaj(&co, plati_s, znova),
            Povel::Pristup(odmietnuty) => self.pristup(odmietnuty),
            Povel::Oznac { id, co, ano, predtym } => self.oznac(&id, co, ano, predtym),
            Povel::Zoznam(u) => self.uprav_zoznam(u),
            Povel::Plan(z, kto) => self.vybav_plan(z, kto),
            Povel::Priebeh(p) => self.priebeh(p, 0),
            Povel::KoniecPrudu(r) => drop(self.server(|k| k.hls_koniec(&r))),
            // vybavené pri príchode
            Povel::Koniec => {}
        }
        self.strazca.uloz(false);
    }

    fn krok(&mut self) {
        if self.adresa.is_none() || self.parovanie.is_some() {
            return;
        }
        let sledovane = self.sledovane();
        let teraz = crate::system::teraz();
        self.zoznam.oprav_hodiny(teraz);
        if self.zoznam.budenie(teraz, sledovane) != Some(Duration::ZERO) {
            return;
        }
        // strana zo servera je novšia než to, čo sa medzitým zmenilo tu
        self.zapracuj_udaje();
        let mut zoznam = std::mem::take(&mut self.zoznam);
        let nacitava = zoznam.nacitava(sledovane);
        let r = zoznam.krok(teraz, sledovane, &mut |f| self.klient()?.strana_titulov(f));
        self.zoznam = zoznam;
        match r {
            KrokTitulov::Nic => return,
            KrokTitulov::Hotovo(zmena) => {
                self.stran += 1;
                for id in self.zoznam.vezmi_posunute() {
                    self.zabudni_podrobnosti(&id);
                }
                let skoncilo = nacitava && !self.zoznam.nacitava(sledovane);
                let mal_spravu = self.citaj(|s| s.stav.sprava.is_some());
                if skoncilo || mal_spravu || (zmena && (!nacitava || self.stran >= UKAZAT_PO)) {
                    self.ukaz(None);
                }
            }
            KrokTitulov::Chyba(Chyba::Nesparovane | Chyba::Odhlasene(_)) => {
                return self.zabudni(Some(ODHLASENE.into()));
            }
            KrokTitulov::Chyba(_) => {
                let t = "Server Kinovny teraz neodpovedá. Skúsim to neskôr sám.";
                self.zmen(|s| s.stav.sprava = Some(t.into()));
            }
        }
        self.uloz_zoznam(false);
    }

    /// Titul dostal nový súbor alebo diel: uložené podrobnosti už neplatia.
    fn zabudni_podrobnosti(&mut self, id: &str) {
        let ulozene = self.pamat.nacitaj(pamat::Druh::Deti, id).map(|(_, j)| j.zapis());
        let ulozene = ulozene.and_then(|t| rozober_deti(t.as_bytes()).ok()).unwrap_or_default();
        let serie: Vec<String> = ulozene.into_iter().map(|p| p.id).collect();
        self.pamat.zabudni(pamat::Druh::Podrobnosti, id);
        serie.iter().chain([&id.to_string()]).for_each(|d| self.pamat.zabudni(pamat::Druh::Deti, d));
        self.zmen(|s| {
            s.karta.podrobnosti.remove(id);
            s.karta.deti.remove(id);
            serie.iter().for_each(|d| drop(s.karta.deti.remove(d)));
        });
    }

    // ------------------------------------------------------------------------------- údaje karty

    /// Čo je na disku a ešte platí, sa zo servera nepýta. Staršie sa ukáže hneď a vymení sa, keď príde nové.
    fn nacitaj_udaj(&mut self, co: &Co, plati_s: i64, znova: bool) {
        let teraz = crate::system::teraz();
        let ma = self.citaj(|s| s.karta.ma(co));
        if !znova
            && !ma
            && let Some((druh, id)) = na_disku(co)
            && let Some((kedy, j)) = self.pamat.nacitaj(druh, id)
        {
            let platne = (0..plati_s).contains(&(teraz - kedy));
            let kde = if platne { Odkial::Disk } else { Odkial::StaryDisk };
            if self.prevezmi(co, &j.zapis(), kedy, kde).is_ok() && platne {
                return;
            }
        }
        let r = match co {
            Co::Prehlad => {
                let etag = self.etag.take().filter(|_| ma);
                match self.server(|k| k.domov_podmienene(etag.as_deref())) {
                    Ok(None) => {
                        self.etag = etag;
                        return self.zmen(|s| s.karta.prehlad_plati(teraz));
                    }
                    Ok(Some((telo, etag))) => {
                        self.etag = etag;
                        Ok(telo)
                    }
                    Err(e) => Err(e),
                }
            }
            Co::Podrobnosti(id) => self.server(|k| k.polozka_json(id)).map(|j| j.zapis().into_bytes()),
            Co::Deti(id) => self.server(|k| k.deti_json(id)).map(|j| j.zapis().into_bytes()),
            Co::Zoznamy => return self.zoznamy(teraz),
            Co::Obsah(id) => return self.obsah(id, teraz),
        };
        let r = r.and_then(|b| {
            let text = String::from_utf8(b).map_err(|_| Chyba::Odpoved("odpoveď nie je text".into()))?;
            self.prevezmi(co, &text, teraz, Odkial::Server)?;
            Ok(text)
        });
        match r {
            Ok(text) => {
                if let (Some((druh, id)), Ok(j)) = (na_disku(co), rozober_json(text.as_bytes())) {
                    self.pamat.uloz(druh, id, teraz, &j);
                }
            }
            Err(e) => self.zmen(|s| s.karta.neprisla(co, text_chyby(&e), teraz)),
        }
    }

    /// Rozloží odpoveď a dá ju karte.
    fn prevezmi(&mut self, co: &Co, telo: &str, kedy: i64, kde: Odkial) -> Result<(), Chyba> {
        let ulozene = kde != Odkial::Server;
        match co {
            Co::Prehlad => {
                let d = rozober_domov(telo.as_bytes())?;
                let mut boli = HashSet::new();
                let bloky = d.bloky.iter().flat_map(|b| d.polozky_bloku(b));
                let vsetky = bloky.chain(d.polozky.values());
                let v: Vec<_> = vsetky.filter(|p| boli.insert(p.id.clone())).cloned().collect();
                let ma_miesto =
                    |p: &lyra_s3::SuhrnPolozky| matches!(p.druh, DruhPolozky::Film | DruhPolozky::Diel);
                let ids: Vec<String> = v.iter().filter(|p| ma_miesto(p)).map(|p| p.id.clone()).collect();
                self.pridaj(v, ulozene);
                self.zmen(|s| {
                    if !ulozene {
                        s.karta.hrane.clear();
                    }
                    kde.zapis(&mut s.karta.prehlad, ids, kedy);
                });
            }
            Co::Podrobnosti(id) => {
                let d = rozober_detail(telo.as_bytes())?;
                self.pridaj(vec![d.suhrn.clone()], ulozene);
                let zanre = d.zanre.clone();
                self.zmen(|s| {
                    kde.zapis(s.karta.podrobnosti.entry(id.clone()).or_default(), Arc::new(d), kedy)
                });
                self.dopln_zanre(id, zanre);
            }
            Co::Deti(id) => {
                let mut v = rozober_deti(telo.as_bytes())?;
                v.retain(|p| p.id != *id);
                let ids = self.pridaj(v, ulozene);
                self.zmen(|s| kde.zapis(s.karta.deti.entry(id.clone()).or_default(), ids, kedy));
            }
            Co::Zoznamy | Co::Obsah(_) => {}
        }
        self.zmen(|s| s.karta.uprac());
        Ok(())
    }

    /// Položky zo servera do karty. Čo povie server práve teraz o divákovi, platí aj pre zoznam titulov; z disku len
    /// vtedy, keď sa o titule nevie nič novšie.
    fn pridaj(&mut self, mut v: Vec<lyra_s3::SuhrnPolozky>, ulozene: bool) -> Vec<String> {
        if ulozene {
            return self.zmen(|s| {
                for p in &mut v {
                    if let Some(u) = s.karta.udaje(&p.id) {
                        p.pouzivatel = u.clone();
                    }
                }
                s.karta.pridaj(v)
            });
        }
        self.nove_udaje.extend(v.iter().map(|p| (p.id.clone(), p.pouzivatel.clone())));
        self.zmen(|s| s.karta.pridaj(v))
    }

    /// Žánre zoznam neposiela; čo povedia podrobnosti, sa zapamätá.
    fn dopln_zanre(&mut self, id: &str, zanre: Vec<String>) {
        if zanre.is_empty() {
            return;
        }
        let mut zmena = false;
        self.zoznam.zmen(&mut |t| {
            if t.id == id && t.zanre != zanre {
                t.zanre.clone_from(&zanre);
                zmena = true;
            }
        });
        if zmena {
            self.neulozene.get_or_insert_with(Instant::now);
        }
    }

    // ---------------------------------------------------------------------------- zoznamy diváka

    fn zoznamy(&mut self, teraz: i64) {
        match self.server(Klient::zoznamy) {
            Ok(v) => self.zmen(|s| {
                // zmenený zoznam sa pri ďalšom otvorení vypýta znova
                let stare = s.karta.zoznamy.hodnota.take().unwrap_or_default();
                for z in &v {
                    let ten_isty = stare.iter().any(|x| x.id == z.id && x.zmeneny == z.zmeneny);
                    if !ten_isty && let Some(o) = s.karta.obsah.get_mut(&z.id) {
                        o.kedy = 0;
                    }
                }
                s.karta.zoznamy.prisla(v, teraz);
            }),
            Err(e) => self.zmen(|s| s.karta.zoznamy.neprisla(text_chyby(&e), teraz)),
        }
    }

    fn obsah(&mut self, id: &str, teraz: i64) {
        match self.server(|k| k.zoznam(id)) {
            Ok(z) => {
                let druh = z.zoznam.druh;
                let ids = self.pridaj(z.polozky, false);
                self.zmen(|s| {
                    s.karta.obsah.entry(id.into()).or_default().prisla(ids.clone(), teraz);
                    s.karta.uprac();
                });
                self.zosulad_znacky(&druh, &ids);
            }
            Err(e) => self.zmen(|s| s.karta.neprisla(&Co::Obsah(id.into()), text_chyby(&e), teraz)),
        }
    }

    /// Obľúbené a Chcem vidieť na serveri sú pravda aj pre tituly, ktoré sa označili inde.
    fn zosulad_znacky(&mut self, druh: &DruhZoznamuServera, ids: &[String]) {
        let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let nove = self.zmen(|s| {
            let mut nove = HashMap::new();
            for t in s.karta.tituly.clone().iter().flat_map(|v| v.iter()) {
                let mut u = s.karta.udaje_titulu(t).clone();
                let znacka = match druh {
                    DruhZoznamuServera::Oblubene => &mut u.oblubene,
                    DruhZoznamuServera::ChcemVidiet => &mut u.na_neskor,
                    _ => return nove,
                };
                let ano = ids.contains(t.id.as_str());
                if std::mem::replace(znacka, ano) != ano {
                    nove.insert(t.id.clone(), u);
                }
            }
            s.karta.udaje.extend(nove.clone());
            nove
        });
        self.nove_udaje.extend(nove);
    }

    fn oznac(&mut self, id: &str, co: Znacka, ano: bool, predtym: Option<UdajePouzivatela>) {
        let r = self.server(|k| match co {
            Znacka::Pozrete => k.pozrete(id, ano),
            Znacka::Oblubene => k.oblubene(id, ano),
            Znacka::Chcem => k.chcem_vidiet(id, ano),
        });
        match r {
            Ok(()) => {
                let u = self.zmen(|s| s.karta.udaje(id).cloned());
                self.nove_udaje.extend(u.map(|u| (id.to_string(), u)));
                let druh = match co {
                    Znacka::Oblubene => DruhZoznamuServera::Oblubene,
                    Znacka::Chcem => DruhZoznamuServera::ChcemVidiet,
                    Znacka::Pozrete => return,
                };
                self.zmen(|s| {
                    let mut zoznamy = s.karta.zoznamy.hodnota.iter().flatten();
                    if let Some(z) = zoznamy.find(|z| z.druh == druh).map(|z| z.id.clone()) {
                        s.karta.v_zozname(&z, id, ano);
                    }
                });
            }
            Err(e) => self.zmen(|s| {
                match predtym {
                    Some(u) => s.karta.udaje.insert(id.into(), u),
                    None => s.karta.udaje.remove(id),
                };
                s.karta.oznam = Some(format!("Označenie sa neuložilo. {}", text_chyby(&e)));
            }),
        }
    }

    fn uprav_zoznam(&mut self, u: UpravaZoznamu) {
        let r = match &u {
            UpravaZoznamu::Novy(meno) => self.server(|k| k.zoznam_novy(meno, None, None)).map(Some),
            UpravaZoznamu::Premenuj(id, meno) => {
                self.server(|k| k.zoznam_uprav(id, Some(meno), None, None)).map(|_| None)
            }
            UpravaZoznamu::Zmaz(id) => self.server(|k| k.zoznam_zmaz(id)).map(|()| None),
            UpravaZoznamu::Titul(z, t, ano) => self.server(|k| k.zoznam_polozka(z, t, *ano)).map(|()| None),
            UpravaZoznamu::Poradie(z, v) => {
                let v: Vec<&str> = v.iter().map(String::as_str).collect();
                self.server(|k| k.zoznam_poradie(z, &v)).map(|()| None)
            }
        };
        self.zmen(|s| match r {
            Ok(novy) => s.karta.zoznam_zmeneny(u, novy),
            Err(e) => s.karta.oznam = Some(format!("Zoznam sa nezmenil. {}", text_chyby(&e))),
        });
    }

    // --------------------------------------------------------------------------------- prehrávanie

    fn vybav_plan(&mut self, z: Box<PlanZiadost>, kto: Kto) {
        let r = self.plan(&z);
        if let Err(Chyba::Odlozene(o)) = &r {
            if *o <= PLAN_POCKA && !self.koniec {
                self.plany.odloz(Instant::now() + *o);
                self.povely.push_front(Povel::Plan(z, kto));
                return;
            }
        } else {
            self.plany.odisiel(*z, Instant::now());
        }
        let r = r.map_err(|e| ChybaZdroja {
            text: text_chyby(&e),
            znova: matches!(e, Chyba::Siet { .. } | Chyba::Odlozene(_)) || e.stav().is_some_and(|s| s >= 429),
        });
        let r = r.and_then(|p| {
            p.ok_or_else(|| ChybaZdroja {
                text: "Tento počítač taký súbor neprehrá. Skús inú verziu titulu.".into(),
                znova: false,
            })
        });
        // človek medzitým odišiel: server nemá pripravovať prúd, ktorý nikto neotvorí
        if let Some(Ok(p)) = kto.daj(r)
            && let Some(r) = p.plan.relacia
        {
            let _ = self.server(|k| k.hls_koniec(&r));
        }
    }

    /// `None` = server nemá nič, čo by počítač prehral.
    fn plan(&mut self, z: &PlanZiadost) -> Result<Option<Prehratelne>, Chyba> {
        let r = self.server(|k| {
            let plan = k.plan(z)?;
            let adresa = k.adresa_planu(&plan)?.map(|u| u.to_string());
            let titulky = plan.titulky.iter().filter_map(|t| {
                let u = k.adresa_titulkov(t.url.as_deref()?, None).ok()?;
                Some((t.clone(), u.to_string()))
            });
            let titulky = titulky.collect();
            Ok((plan, adresa, titulky))
        });
        let (plan, adresa, titulky) = r?;
        let Some(adresa) = adresa else { return Ok(None) };
        let mut nazvy = None;
        if self.citaj(|s| s.karta.nazvy(&z.polozka).is_none()) {
            let co = Co::Podrobnosti(z.polozka.clone());
            self.nacitaj_udaj(&co, co.plati_s(), false);
            nazvy = self.citaj(|s| s.karta.nazvy(&z.polozka));
        }
        Ok(Some(Prehratelne { plan, adresa, titulky, nazvy }))
    }

    /// Pošle, kde sa vo filme je, a kým server neodpovie inak, zapíše si to aj program.
    fn priebeh(&mut self, p: Box<Priebeh>, pokus: usize) {
        // film ešte dohráva, ale človek medzitým Kinovnu odpojil
        if self.adresa.is_none() {
            return;
        }
        self.odlozene.retain(|x| x.0.polozka != p.polozka);
        let id = p.polozka.clone();
        let pozrete = |v: &Self| v.citaj(|s| s.karta.udaje(&id).is_some_and(|u| u.pozrete));
        let predtym = pozrete(self);
        self.zapis_miesto(&id, |u| odhad(u, &p));
        if p.udalost == lyra_s3::UdalostPriebehu::Start {
            self.zmen(|s| s.karta.hra_sa(&id));
        }
        match self.server(|k| k.priebeh(&p)) {
            Ok(Some(nove)) => self.zapis_miesto(&id, |u| *u = nove),
            Ok(None) => {}
            Err(Chyba::Siet { .. }) if !self.koniec => {
                if let Some(za) = PRIEBEH_ZNOVA.get(pokus) {
                    self.odlozene.push((p, pokus + 1, Instant::now() + *za));
                }
            }
            Err(_) => {}
        }
        if !predtym && pozrete(self) {
            // v prehľade má byť už ďalší diel
            self.zmen(|s| s.karta.prehlad.kedy = 0);
        }
    }

    fn zapis_miesto(&mut self, id: &str, zmena: impl FnOnce(&mut UdajePouzivatela)) {
        let u = self.zmen(|s| {
            let u = s.karta.udaje_mut(id);
            zmena(u);
            u.clone()
        });
        self.nove_udaje.insert(id.into(), u);
    }

    /// Čo sa dnes pozeralo, má byť po ďalšom spustení v prehľade: uložený už neplatí.
    fn prehlad_je_stary(&self) {
        if self.citaj(|s| !s.karta.hrane.is_empty())
            && let Some((_, j)) = self.pamat.nacitaj(pamat::Druh::Prehlad, "")
        {
            self.pamat.uloz(pamat::Druh::Prehlad, "", 0, &j);
        }
    }

    // ------------------------------------------------------------------------------------ obrázky

    /// Token a šírky náhľadov pre vlákna obrázkov.
    fn pristup(&mut self, odmietnuty: bool) {
        let sirky = self.sirky();
        let r = self.server(|k| {
            if odmietnuty {
                k.obnov()?;
            } else {
                // keď sa obnoviť nedá, doterajší token ešte môže platiť
                let _ = k.obnov_ak_treba();
            }
            let token = k.hlavicka_obrazka().ok_or(Chyba::Nesparovane)?;
            Ok((token, k.do_obnovy()))
        });
        let p = r.ok().zip(self.adresa.clone()).map(|((token, plati), server)| {
            let plati = plati.unwrap_or(Duration::from_secs(600)).max(Duration::from_secs(30));
            let token = token.trim_start_matches("Bearer ").to_string();
            Pristup { server, token, dokedy: Instant::now() + plati, sirky }
        });
        self.obrazky.nastav_pristup(p);
    }

    /// Šírky zo súboru, raz za mesiac zo servera.
    fn sirky(&mut self) -> Vec<u32> {
        let teraz = crate::system::teraz();
        let c = self.priecinok.join("pamat").join(SUBOR_SIROK);
        let t = std::fs::read_to_string(&c).unwrap_or_default();
        let mut slova = t.split_whitespace();
        let kedy = slova.next().and_then(|k| k.parse::<i64>().ok()).unwrap_or(0);
        let ulozene: Vec<u32> = slova.filter_map(|s| s.parse().ok()).collect();
        if (0..SIRKY_PLATIA_S).contains(&(teraz - kedy)) {
            return ulozene;
        }
        let Ok(n) = self.server(Klient::nastavenie_servera) else { return ulozene };
        let sirky = n.sirky_obrazkov.iter().map(|s| format!(" {s}")).collect::<String>();
        let _ = std::fs::write(&c, format!("{teraz}{sirky}\n"));
        n.sirky_obrazkov
    }

    // ----------------------------------------------------------------------------------- párovanie

    fn zacni_parovanie(&mut self, adresa: String) {
        self.parovanie = None;
        let r = self.novy_klient(&adresa).and_then(|mut k| {
            k.platforma = "windows".into();
            let p = match k.parovanie_zacni(MENO_ZARIADENIA) {
                // server, ktorý túto platformu nepozná
                Err(e) if matches!(e.stav(), Some(400 | 422)) => {
                    k.platforma = lyra_s3::PLATFORMA.into();
                    k.parovanie_zacni(MENO_ZARIADENIA)
                }
                r => r,
            }?;
            Ok((k, p))
        });
        match r {
            Ok((klient, p)) => {
                let teraz = Instant::now();
                let kod = p.kod.clone();
                let plati_s = p.plati_s.unwrap_or(600).min(3600);
                let dokedy = teraz + Duration::from_secs(plati_s);
                let dalsia = teraz + p.interval();
                self.parovanie = Some(Cakanie { klient, adresa, p, dalsia, dokedy });
                self.zmen(|s| {
                    s.stav.kod_do = crate::system::teraz() + plati_s as i64;
                    (s.stav.kod, s.stav.sprava) = (Some(kod), None);
                });
            }
            Err(e) => {
                let t = match e {
                    Chyba::Siet { .. } => "Na server Kinovny sa nedá pripojiť. Skontroluj adresu.",
                    _ => "Server na tejto adrese neodpovedal ako Kinovna. Skontroluj adresu.",
                };
                self.koniec_parovania(Some(t.into()));
            }
        }
    }

    fn koniec_parovania(&mut self, sprava: Option<String>) {
        self.parovanie = None;
        self.zmen(|s| (s.stav.kod, s.stav.sprava) = (None, sprava));
    }

    fn over_parovanie(&mut self) {
        let Some(c) = &mut self.parovanie else { return };
        let prepadol = "Kód už neplatí. Vypýtaj si nový.";
        match c.klient.parovanie_over(&c.p.kod) {
            Ok(StavParovania::Schvalene(_)) => {
                let Some(c) = self.parovanie.take() else { return };
                self.vymaz_udaje();
                let ulozene = (self.tajne.uloz)(&self.priecinok, TAJNA_ADRESA, &c.adresa);
                self.klient = Some((c.klient, Instant::now()));
                self.zoznam = ZoznamTitulov::novy(&lyra_s3::tituly::odtlacok_servera(&c.adresa));
                self.adresa = Some(c.adresa);
                self.zmen(|s| s.stav.kod = None);
                self.ukaz(ulozene.err().map(|e| format!("Spárovanie sa nepodarilo uložiť ({e}).")));
            }
            Ok(StavParovania::Prepadol) => self.koniec_parovania(Some(prepadol.into())),
            Ok(StavParovania::Iny(_)) => {
                self.koniec_parovania(Some("Server spárovanie odmietol.".into()));
            }
            Ok(StavParovania::Caka) | Err(_) if Instant::now() >= c.dokedy => {
                self.koniec_parovania(Some(prepadol.into()));
            }
            // výpadok siete otázku len odloží
            Ok(StavParovania::Caka) | Err(_) => c.dalsia = Instant::now() + c.p.interval(),
        }
    }

    /// Čo program o serveri a divákovi na ňom vie, v pamäti aj na disku.
    fn vymaz_udaje(&mut self) {
        self.pamat.vymaz();
        self.obrazky.vymaz();
        let _ = std::fs::remove_file(self.priecinok.join("pamat").join(SUBOR_SIROK));
        self.nove_udaje.clear();
        self.odlozene.clear();
        (self.neulozene, self.etag) = (None, None);
        self.zmen(|s| {
            let verzia = s.karta.verzia;
            s.karta = super::karta::Karta { verzia, ..Default::default() };
        });
    }

    /// Človek Kinovnu odpojil. V počítači po nej neostane nič, aj keď server neodpovie.
    fn odhlas(&mut self) {
        let vie = self.adresa.clone().is_none_or(|a| {
            self.novy_klient(&a).is_ok_and(|mut k| {
                let _ = k.obnov_ak_treba();
                k.odhlas().is_ok()
            })
        });
        self.zabudni(None);
        if !vie {
            let t = "Kinovna je v tomto počítači odpojená, server však neodpovedal a nevie o tom. Tento počítač \
                     odober aj na serveri, v zozname zariadení.";
            self.zmen(|s| s.karta.oznam = Some(t.into()));
        }
    }

    /// Odhlásenie: adresa, tokeny, zoznam aj uložené odpovede preč.
    fn zabudni(&mut self, sprava: Option<String>) {
        for m in [TAJNA_ADRESA, TAJNY_TOKEN] {
            let _ = (self.tajne.zmaz)(&self.priecinok, m);
        }
        for c in [self.subor(), self.novy_subor()] {
            let _ = std::fs::remove_file(c);
        }
        (self.adresa, self.klient, self.parovanie) = (None, None, None);
        self.zoznam = ZoznamTitulov::novy("");
        self.vymaz_udaje();
        self.zmen(|s| s.stav.kod = None);
        self.ukaz(sprava);
    }
}

/// Údaje diváka po hlásení miesta, kým ich server nepovie presne.
fn odhad(u: &mut UdajePouzivatela, p: &Priebeh) {
    let podiel = p.dlzka_ms.filter(|d| *d > 0).map(|d| (p.pozicia_ms as f64 / d as f64).min(1.0));
    u.zacate = true;
    (u.pozicia_ms, u.priebeh) = (Some(p.pozicia_ms), podiel);
    if podiel.is_some_and(|x| x >= POZRETE_OD) {
        (u.pozrete, u.pozicia_ms, u.priebeh) = (true, None, None);
    } else if podiel.is_some_and(|x| x > 0.0) {
        u.pozrete = false;
    }
}

/// Kde na disku odpoveď je; zoznamy diváka sa neukladajú.
fn na_disku(co: &Co) -> Option<(pamat::Druh, &str)> {
    match co {
        Co::Prehlad => Some((pamat::Druh::Prehlad, "")),
        Co::Podrobnosti(id) => Some((pamat::Druh::Podrobnosti, id)),
        Co::Deti(id) => Some((pamat::Druh::Deti, id)),
        Co::Zoznamy | Co::Obsah(_) => None,
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kinovna::obrazky::Okolie;

    fn bez_tajnych() -> UloziskoTajnych {
        UloziskoTajnych { uloz: |_, _, _| Ok(()), nacitaj: |_, _| None, zmaz: |_, _| Ok(()) }
    }

    /// Kinovna odpojená počas filmu: koniec filmu ešte príde a vlákno potom musí spať, nie sa budiť dookola.
    #[test]
    fn po_odpojeni_vlakno_spi() {
        let d = std::env::temp_dir().join(format!("orchidea-kinovna-spi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let strazca = Strazca::novy(d.join("pocty.txt"));
        let okolie =
            Okolie { strazca: strazca.clone(), hotovo: Arc::new(|| ()), treba_pristup: Arc::new(|_| ()) };
        let obrazky = Arc::new(Obrazky::spusti(&d, &okolie));
        let zapnute = ZapnuteTituly { filmy: false, serialy: false };
        let spolocne = Arc::<Mutex<Spolocne>>::default();
        let mut v =
            Vlakno::nove(d.clone(), bez_tajnych(), zapnute, Arc::new(|| ()), spolocne, strazca, obrazky);
        v.adresa = Some("http://127.0.0.1:1".into());
        v.zabudni(None);
        v.vybav(Povel::Priebeh(Box::new(Priebeh::nove("f1", 60_000, lyra_s3::UdalostPriebehu::Stop))));
        v.vybav(Povel::Zapnute(zapnute));
        assert_eq!(v.budenie(), None, "nie je na čo sa budiť");
        // aj keby údaje ostali odinakiaľ
        v.nove_udaje.insert("f1".into(), UdajePouzivatela::default());
        v.vybav(Povel::Zapnute(zapnute));
        assert!(v.budenie().is_some());
        v.samo();
        assert_eq!(v.budenie(), None);
        v.obrazky.ukonci(Instant::now());
        let _ = std::fs::remove_dir_all(&d);
    }
}
