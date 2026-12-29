//! Zosúladenie záznamov jedného programu so službou „výmena“. Sieť, čas, náhodu a uloženie stavu dodá program
//! ([`Sluzba`], [`Okolie`]); čo je v záznamoch, tu nie je známe.
//!
//! Program povie, čo má byť v jeho záznamoch ([`Klient::nastav`]), a z času na čas spustí [`Klient::kolo`]. Potom
//! prečíta cudzie záznamy ([`Klient::cudzie`]), prevezme zmiznuté ([`Klient::zmiznute`]) a spojí svoje, ktoré sú na
//! serveri novšie ([`Klient::zober_novsi`]). Všetko sa drží v [`Stav`], takže prerušenie v ktoromkoľvek kroku nič
//! nestratí:
//! - hotový obal sa pamätá, kým server neodpovie, a po výpadku sa pošle ten istý,
//! - pri odmietnutom poradí sa najprv prečíta, čo server má, a až potom sa zapíše s vyšším poradím,
//! - chýbajúci cudzí záznam sa posudzuje, až keď prišli všetky strany zmien,
//! - čítanie všetkého má pri každej strane `vsetko=1`; číslo zmeny sa natrvalo použije až po jeho konci a po novom
//!   spustení sa začína odznova,
//! - raz za deň sa prečíta všetko od začiatku. Len tak sa zistí, že sa databáza vrátila zo zálohy a medzitým do nej
//!   zapísal niekto iný: naše stratené záznamy sa zapíšu znova a zmazané, ktoré sa vrátili, sa zmažú,
//! - záznam, ktorý má naše označenie, ale nepoznáme ho (počítač obnovený zo staršej zálohy), program prevezme
//!   a na serveri sa zmaže,
//! - žiadna chyba servera nezmaže údaje v počítači.

use std::collections::{BTreeMap, BTreeSet};

use orchidea_kryptografia::Odtlacok;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_media::json::{self, Json};

use crate::obal::{Chyba, Kluce, Meno, NAJVIAC_OBSAH, Poradie, Posledny, Prijem};

const FORMAT: &str = "vymena-stav";
/// Záznam sa na serveri obnoví aj bez zmeny (server maže po 90 dňoch, dohoda je aspoň raz za 30).
const OBNOV_PO_S: i64 = 20 * 86_400;
/// Ako často sa prečíta všetko; každý program k tomu pridá vlastný posun do [`UPLNE_POSUN_S`], aby sa počítače
/// nepýtali naraz. Služba to žiada najneskôr 30 hodín po poslednom dokončenom; hodina navyše je na odstup
/// medzi kolami a na samotné čítanie.
const UPLNE_PO_S: i64 = 86_400;
const UPLNE_POSUN_S: i64 = 5 * 3600;
/// Keď v našich záznamoch píše niekto iný aj po tom, čo sme sa raz zosúladili, je to skopírovaný počítač. Raz sa
/// to stane aj po obnove zo zálohy, dvakrát do tejto doby nie.
const KOPIA_S: i64 = 30 * 86_400;
const DEN_S: i64 = 86_400;
/// Koľko vlastných zmazaných mien sa pamätá.
const NAJVIAC_ZMAZANYCH: usize = 4000;
/// Predlžovanie odstupu po poruche: 1, 2, 4 … najviac 30 minút.
const ODSTUP_S: i64 = 60;
const NAJVIAC_ODSTUP_S: i64 = 30 * 60;
/// Súbeh na serveri (503 s krátkym `Retry-After`) sa zopakuje hneď, najviac toľkokrát.
const HNED_ZNOVA: usize = 3;
const HNED_ZNOVA_S: i64 = 5;
/// Plná domácnosť: zapisuje sa až po zmazaní niečoho na serveri, najneskôr o deň.
const PLNA_S: i64 = 86_400;
/// Poistka proti službe, ktorá by strany posielala donekonečna (25 MB po najviac 50 záznamoch je hlboko pod tým).
const NAJVIAC_STRAN: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metoda {
    Get,
    Put,
    Post,
    Delete,
}

/// Jedno volanie služby; adresu servera a hlavičku `Authorization` ([`Volanie::pristup`]) doplní program.
#[derive(Clone, PartialEq, Eq)]
pub struct Volanie<'a> {
    pub metoda: Metoda,
    pub cesta: String,
    pub pristup: String,
    pub hlavicka: Option<(&'static str, String)>,
    pub telo: Option<&'a str>,
}

/// Prístup ani zakladací kód sa nikdy nevypíšu.
impl std::fmt::Debug for Volanie<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Volanie({:?} {})", self.metoda, self.cesta)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Odpoved {
    pub stav: u16,
    /// `Retry-After` v sekundách
    pub pockaj_s: Option<i64>,
    pub telo: String,
}

pub trait Sluzba {
    /// `None` = bez spojenia alebo bez celej odpovede.
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved>;
}

pub trait Okolie {
    /// Sekundy od roku 1970.
    fn teraz(&self) -> i64;
    /// Bajty zo systémového zdroja náhody; `false` = nie sú, nič sa nezašifruje.
    fn nahoda(&mut self, b: &mut [u8]) -> bool;
    /// Uloží stav; volá sa pred každým zápisom na server.
    fn uloz(&mut self, s: &Stav);
    /// Krátke počkanie pred zopakovaním volania.
    fn pockaj(&mut self, _s: i64) {}
}

/// Prečo sa synchronizácia zastavila; znova ju spustí len človek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zastavene {
    /// server túto domácnosť nepozná
    Neznama,
    /// domácnosť bola natrvalo zrušená
    Zrusena,
}

/// Čo treba povedať o poslednom kole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kolo {
    Hotovo,
    /// služba alebo spojenie nefunguje, ďalší pokus najskôr v tomto čase
    Cakaj(i64),
    /// domácnosť na serveri je plná; čítanie funguje ďalej
    Plna,
    Zastavene(Zastavene),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zalozenie {
    Hotovo,
    ZlyKod,
    /// služba už má najviac domácností
    Plno,
    /// skúsiť neskôr
    Neskor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zrusenie {
    Hotovo,
    /// server túto domácnosť nepozná, nič nezmazal
    Neznama,
    /// skúsiť neskôr
    Neskor,
}

/// Obal pripravený na odoslanie.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Caka {
    poradie: Poradie,
    obal: String,
    /// odtlačok obsahu v obale
    obsah: String,
}

/// Záznam, ktorý píše tento program.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Nas {
    meno: Meno,
    /// najvyššie použité alebo na serveri videné poradie; 0 = ešte žiadne
    poradie: u64,
    obsah: String,
    caka: Option<Caka>,
    /// odtlačok obsahu, ktorý server má, a kedy ho potvrdil
    potvrdeny: Option<(String, i64)>,
    /// najmenší odstup dvoch zápisov
    odstup_s: i64,
    /// na serveri je pod naším menom niečo novšie, čo treba najprv spojiť
    novsi: Option<String>,
    /// odtlačok obsahu, ktorý server odmietol (priveľký, zlý tvar), a kedy; ten istý sa skúsi znova až o deň
    odmietnuty: Option<(String, i64)>,
    /// server pod naším menom drží niečo, čo sme nezašifrovali: záznam dostane nové meno
    pokazene: bool,
}

/// Záznam iného programu.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cudzi {
    posledny: Posledny,
    obsah: String,
    zmizol: Zmizol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zmizol {
    Nie,
    /// chýba na serveri, program ho ešte neprevzal
    Ano,
    /// prevzatý; pamätá sa len poradie, aby server nemohol vrátiť starý
    Prevzaty,
}

/// Všetko, čo si treba pamätať medzi spusteniami. Tajomstvo v ňom nie je.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stav {
    /// označenie programu, ktorý tieto záznamy píše
    zariadenie: String,
    nase: BTreeMap<String, Nas>,
    cudzie: BTreeMap<String, Cudzi>,
    /// mená našich záznamov, ktoré treba na serveri zmazať
    zmazat: BTreeMap<String, u64>,
    /// mená, ktoré sme už zmazali; keby sa vrátili, zmažú sa znova
    zmazane: BTreeMap<String, u64>,
    /// kedy sa naposledy prečítalo všetko
    uplne: i64,
    /// posledná prečítaná zmena
    od: u64,
    /// číta sa všetko od začiatku: mená, ktoré už prišli, a kedy sa začalo
    cele: Option<BTreeSet<String>>,
    cele_od: i64,
    zastavene: Option<Zastavene>,
    zastavene_od: i64,
    cakaj_do: i64,
    plna_do: i64,
    neuspechov: u32,
    /// kedy sme v našich záznamoch prvý raz našli cudzí zápis (0 = nenašli)
    cudzi_zapis: i64,
    /// odvtedy už bolo všetko zosúladené
    usadene: bool,
    kopia: bool,
    /// obsah záznamov, ktoré tento program písal pod predošlým označením; program ho ešte neprevzal
    prevziat: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Klient {
    kluce: Kluce,
    zariadenie: String,
    stav: Stav,
}

/// Číslo zmeny, meno a poradie s obalom; bez nich je záznam zmazaný.
type ZmenaZaznamu = (u64, Meno, Option<(Poradie, String)>);

/// Jedna strana zmien.
struct Strana {
    zmeny: Vec<ZmenaZaznamu>,
    cislo: u64,
    dalsie: bool,
    nacitaj_vsetko: bool,
}

fn odtlacok(t: &str) -> String {
    Sha256::z(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

impl Klient {
    /// `zariadenie` je označenie tohto programu na tomto počítači, ktoré je aj v obsahu jeho záznamov.
    pub fn novy(kluce: Kluce, zariadenie: &str, stav: Stav) -> Klient {
        let mut k = Klient { kluce, zariadenie: zariadenie.into(), stav };
        let ine = !k.stav.zariadenie.is_empty() && k.stav.zariadenie != zariadenie;
        if ine {
            // program prišiel o svoje označenie, možno aj o údaje: obsah sa mu vráti a pod starými menami by
            // ostatní nový obsah odmietli
            let stare = std::mem::take(&mut k.stav.nase);
            k.stav.prevziat.extend(stare.iter().map(|(nazov, n)| (nazov.clone(), n.obsah.clone())));
            if k.stav.kopia {
                k.nova_totoznost(zariadenie);
            } else {
                k.stav.zmazat.extend(stare.values().map(|n| (n.meno.text(), n.poradie)));
            }
        }
        k.stav.zariadenie = zariadenie.into();
        k
    }

    /// Je to záznam, ktorý kedysi zapísal tento program?
    fn osirely(&self, c: &Cudzi) -> bool {
        !self.zariadenie.is_empty() && c.posledny.zariadenie.as_deref() == Some(self.zariadenie.as_str())
    }

    pub fn stav(&self) -> &Stav {
        &self.stav
    }

    /// Čo má byť v našom zázname `nazov` (vnútorný názov, server ho nevidí). Rovnaký obsah nič nespustí.
    pub fn nastav(
        &mut self,
        nazov: &str,
        obsah: &str,
        odstup_s: i64,
        o: &mut dyn Okolie,
    ) -> Result<(), Chyba> {
        if obsah.len() > NAJVIAC_OBSAH {
            return Err(Chyba::Velky);
        }
        if let Some(n) = self.stav.nase.get_mut(nazov) {
            n.odstup_s = odstup_s;
            if n.obsah != obsah {
                n.obsah = obsah.into();
            }
            return Ok(());
        }
        let mut b = [0; 16];
        if !o.nahoda(&mut b) {
            return Err(Chyba::Nahoda);
        }
        let nas = Nas {
            meno: Meno::nove(b),
            poradie: 0,
            obsah: obsah.into(),
            caka: None,
            potvrdeny: None,
            odstup_s,
            novsi: None,
            odmietnuty: None,
            pokazene: false,
        };
        self.stav.nase.insert(nazov.into(), nas);
        Ok(())
    }

    /// Náš záznam už netreba. Meno sa znova nepoužije, záznam s tým istým názvom dostane nové.
    pub fn zmaz(&mut self, nazov: &str) {
        if let Some(n) = self.stav.nase.remove(nazov) {
            self.stav.zmazat.insert(n.meno.text(), n.poradie);
        }
    }

    /// Názvy našich záznamov.
    pub fn nase(&self) -> impl Iterator<Item = &str> {
        self.stav.nase.keys().map(String::as_str)
    }

    /// Už sa aspoň raz prečítalo všetko, čo na serveri je?
    pub fn precitane(&self) -> bool {
        self.stav.uplne > 0
    }

    /// Má server všetko, čo mu chceme poslať?
    pub fn odoslane(&self) -> bool {
        self.stav.zmazat.is_empty() && self.stav.nase.values().all(|n| n.novsi.is_none() && n.potvrdeny())
    }

    /// Časť údajov server neprijal.
    pub fn odmietnute(&self) -> bool {
        self.stav.nase.values().any(Nas::odmietnute)
    }

    /// Je teraz čo zapísať (novší obsah, ktorému už uplynul odstup, alebo mazanie)?
    pub fn treba_zapisat(&self, teraz: i64) -> bool {
        !self.stav.zmazat.is_empty() || self.stav.nase.values().any(|n| n.treba(teraz, false))
    }

    /// Obsahy platných cudzích záznamov.
    pub fn cudzie(&self) -> impl Iterator<Item = &str> {
        let platne = self.stav.cudzie.values().filter(|c| c.zmizol == Zmizol::Nie && !self.osirely(c));
        platne.map(|c| c.obsah.as_str())
    }

    /// Záznamy, ktoré už nikto nepíše: cudzie, čo zo servera zmizli, a naše osirelé. Meno a posledný obsah; program
    /// ich prevezme a potvrdí cez [`Klient::prevzate`].
    pub fn zmiznute(&self) -> impl Iterator<Item = (&str, &str)> {
        let hotovo = self.stav.cele.is_none();
        let z = self.stav.cudzie.iter().filter(move |(_, c)| {
            hotovo && (c.zmizol == Zmizol::Ano || c.zmizol == Zmizol::Nie && self.osirely(c))
        });
        z.map(|(m, c)| (m.as_str(), c.obsah.as_str()))
    }

    pub fn prevzate(&mut self, meno: &str) {
        let Some(c) = self.stav.cudzie.get(meno) else { return };
        if c.zmizol == Zmizol::Nie && self.osirely(c) {
            self.stav.zmazat.insert(meno.into(), c.posledny.poradie.cislo());
        } else if c.zmizol != Zmizol::Ano {
            return;
        }
        if let Some(c) = self.stav.cudzie.get_mut(meno) {
            (c.zmizol, c.obsah) = (Zmizol::Prevzaty, String::new());
        }
    }

    /// Náš obsah, ktorý program nemusí mať: novší pod naším menom na serveri (počítač obnovený zo zálohy; kým sa
    /// nespojí, záznam sa nezapisuje) alebo spod predošlého označenia. Program ho spojí so svojím a hneď uloží.
    pub fn zober_novsi(&mut self) -> Option<(String, String)> {
        if let Some(x) = self.stav.prevziat.pop() {
            return Some(x);
        }
        self.stav.nase.iter_mut().find_map(|(k, n)| Some((k.clone(), n.novsi.take()?)))
    }

    /// Ten istý stav používa aj iný počítač (skopírovaný disk). Kým program nedostane nové označenie
    /// ([`Klient::nova_totoznost`]), nič nezapisuje.
    pub fn skopirovany(&self) -> bool {
        self.stav.kopia
    }

    /// Program má nové označenie a jeho záznamy dostanú nové mená. Doterajšie ostanú na serveri druhému počítaču
    /// a prečítajú sa ako cudzie; keby ich nepísal nikto, server ich po čase zmaže.
    pub fn nova_totoznost(&mut self, zariadenie: &str) {
        self.zariadenie = zariadenie.into();
        self.stav.zariadenie = zariadenie.into();
        self.stav.nase.clear();
        self.stav.zmazat.clear();
        self.stav.zmazane.clear();
        (self.stav.cudzi_zapis, self.stav.usadene, self.stav.kopia) = (0, false, false);
        (self.stav.od, self.stav.cele) = (0, None);
    }

    /// V našom zázname je niečo, čo sme nezapísali.
    fn pise_iny(&mut self, teraz: i64) {
        let s = &mut self.stav;
        if s.cudzi_zapis > 0 && s.usadene && (0..=KOPIA_S).contains(&(teraz - s.cudzi_zapis)) {
            s.kopia = true;
        } else if s.cudzi_zapis == 0 || s.usadene {
            (s.cudzi_zapis, s.usadene) = (teraz, false);
        }
    }

    pub fn zastavene(&self) -> Option<Zastavene> {
        self.stav.zastavene
    }

    /// Nič sa nevolá, kým človek nechce. Neznámu domácnosť program raz za deň overí sám: 404 môže byť aj prechodná
    /// chyba služby.
    pub fn stoji(&self, teraz: i64) -> bool {
        match self.stav.zastavene {
            None => false,
            Some(Zastavene::Zrusena) => true,
            Some(Zastavene::Neznama) => (0..DEN_S).contains(&(teraz - self.stav.zastavene_od)),
        }
    }

    /// Človek chce skúsiť znova po [`Zastavene::Neznama`] alebo nečakať na odstup po poruche.
    pub fn skus_znova(&mut self) {
        (self.stav.zastavene, self.stav.neuspechov) = (None, 0);
        self.stav.cakaj_do = 0;
    }

    fn volanie<'a>(&self, metoda: Metoda, cesta: String, telo: Option<&'a str>) -> Volanie<'a> {
        Volanie { metoda, cesta, pristup: self.kluce.pristup(), hlavicka: None, telo }
    }

    /// Založí domácnosť; zakladací kód sa nikam neukladá.
    pub fn zaloz(&mut self, s: &mut dyn Sluzba, zakladaci_kod: &str) -> Zalozenie {
        let kod = zakladaci_kod.trim();
        if kod.is_empty() || !kod.bytes().all(|b| b.is_ascii_graphic()) {
            return Zalozenie::ZlyKod;
        }
        let mut v = self.volanie(Metoda::Post, "/domacnost".into(), None);
        v.hlavicka = Some(("Zakladaci-Secret", kod.into()));
        match s.volaj(&v).map(|o| o.stav) {
            // 409: domácnosť už vznikla, len sa stratila odpoveď
            Some(200 | 201 | 409) => {
                self.skus_znova();
                Zalozenie::Hotovo
            }
            Some(400 | 404) => Zalozenie::ZlyKod,
            Some(507) => Zalozenie::Plno,
            _ => Zalozenie::Neskor,
        }
    }

    /// Zmaže všetko zo servera a natrvalo zruší domácnosť. Údaje v počítači ostávajú.
    pub fn zrus_domacnost(&mut self, s: &mut dyn Sluzba) -> Zrusenie {
        let v = self.volanie(Metoda::Delete, "/domacnost".into(), None);
        match s.volaj(&v).map(|o| o.stav) {
            Some(200 | 204 | 410) => {
                self.stav.zastavene = Some(Zastavene::Zrusena);
                Zrusenie::Hotovo
            }
            // server tento prístup nepozná: nič nezmazal, údaje môžu byť na inej adrese
            Some(404) => {
                self.stav.zastavene = Some(Zastavene::Neznama);
                Zrusenie::Neznama
            }
            _ => Zrusenie::Neskor,
        }
    }

    /// Prečíta zmeny a zapíše, čo treba. `hned` = nečakať na odstup medzi zápismi (program sa zatvára).
    pub fn kolo(&mut self, s: &mut dyn Sluzba, o: &mut dyn Okolie, hned: bool) -> Kolo {
        let teraz = o.teraz();
        if let Some(z) = self.stav.zastavene.filter(|_| self.stoji(teraz)) {
            return Kolo::Zastavene(z);
        }
        self.stav.zastavene = None;
        // hodiny posunuté dozadu nesmú synchronizáciu zastaviť na dlho
        if teraz < self.stav.cakaj_do && self.stav.cakaj_do - teraz <= 2 * 86_400 {
            return Kolo::Cakaj(self.stav.cakaj_do);
        }
        let vysledok = match self.citaj(s, teraz) {
            Ok(()) if self.stav.kopia => Ok(Kolo::Hotovo),
            Ok(()) => self.zapis(s, o, teraz, hned),
            Err(k) => Err(k),
        };
        let kolo = match vysledok {
            Ok(k) => {
                (self.stav.neuspechov, self.stav.cakaj_do) = (0, 0);
                let osirele = self.stav.cudzie.values().any(|c| c.zmizol == Zmizol::Nie && self.osirely(c));
                let zapisane = |n: &Nas| n.novsi.is_none() && (n.potvrdeny() || n.odmietnute());
                self.stav.usadene |=
                    self.stav.zmazat.is_empty() && self.stav.nase.values().all(zapisane) && !osirele;
                k
            }
            Err(k) => k,
        };
        o.uloz(&self.stav);
        kolo
    }

    /// Odpoveď, ktorá nie je pri volaní dohodnutá: čakať alebo zastaviť.
    fn chyba(&mut self, odp: Option<&Odpoved>, teraz: i64) -> Kolo {
        let zastav = match odp.map(|o| o.stav) {
            Some(404) => Some(Zastavene::Neznama),
            Some(410) => Some(Zastavene::Zrusena),
            _ => None,
        };
        if let Some(z) = zastav {
            (self.stav.zastavene, self.stav.zastavene_od) = (Some(z), teraz);
            return Kolo::Zastavene(z);
        }
        let pockaj = odp.and_then(|o| o.pockaj_s).map(|p| p.clamp(1, 86_400));
        let po = match (odp.map(|o| o.stav), pockaj) {
            (Some(429), Some(p)) => p,
            // aj 429 bez údaja: denný limit celej služby, odpovedá za ňu poskytovateľ
            _ => {
                let po = (ODSTUP_S << self.stav.neuspechov.min(5)).min(NAJVIAC_ODSTUP_S);
                self.stav.neuspechov += 1;
                po.max(pockaj.unwrap_or(0).min(NAJVIAC_ODSTUP_S))
            }
        };
        self.stav.cakaj_do = teraz + po;
        Kolo::Cakaj(self.stav.cakaj_do)
    }

    fn citaj(&mut self, s: &mut dyn Sluzba, teraz: i64) -> Result<(), Kolo> {
        // čítanie všetkého, ktoré sa ťahá viac ako deň, sa začne znova
        let od_kedy = if self.stav.cele.is_some() { self.stav.cele_od } else { self.stav.uplne };
        let po = if self.stav.cele.is_some() { UPLNE_PO_S } else { UPLNE_PO_S + self.posun_uplneho() };
        if !(0..po).contains(&(teraz - od_kedy)) || self.stav.cele.is_none() && self.stav.od == 0 {
            self.odznova(teraz);
        }
        for _ in 0..NAJVIAC_STRAN {
            let vsetko = if self.stav.cele.is_some() { "&vsetko=1" } else { "" };
            let v = self.volanie(Metoda::Get, format!("/zmeny?od={}{vsetko}", self.stav.od), None);
            let odp = s.volaj(&v);
            let strana = odp.as_ref().filter(|o| o.stav == 200).and_then(|o| Strana::citaj(&o.telo));
            let Some(strana) = strana else { return Err(self.chyba(odp.as_ref(), teraz)) };
            // server sa mohol vrátiť zo zálohy: potom má nižšie číslo než my
            if (strana.nacitaj_vsetko || strana.cislo < self.stav.od) && self.stav.od > 0 {
                self.odznova(teraz);
                continue;
            }
            // číslo, ktoré sa neposúva, by sa pýtalo donekonečna
            if strana.dalsie && strana.cislo == self.stav.od {
                return Err(self.chyba(None, teraz));
            }
            for (_, meno, zaznam) in &strana.zmeny {
                match zaznam {
                    Some((poradie, obal)) => self.prisiel(*meno, *poradie, obal, teraz),
                    None => self.zmizol(*meno),
                }
            }
            self.stav.od = strana.cislo;
            if !strana.dalsie {
                self.vsetko_prislo(teraz);
                return Ok(());
            }
        }
        Err(self.chyba(None, teraz))
    }

    /// Stály posun úplného čítania podľa označenia programu.
    fn posun_uplneho(&self) -> i64 {
        let h = Sha256::z(self.zariadenie.as_bytes());
        if self.zariadenie.is_empty() {
            0
        } else {
            i64::from(u16::from_be_bytes([h[0], h[1]])) * UPLNE_POSUN_S / 65_536
        }
    }

    /// Začne sa čítať všetko; zoznam prečítaných mien je nový.
    fn odznova(&mut self, teraz: i64) {
        (self.stav.od, self.stav.cele, self.stav.cele_od) = (0, Some(BTreeSet::new()), teraz);
    }

    fn prisiel(&mut self, meno: Meno, poradie: Poradie, obal: &str, teraz: i64) {
        let m = meno.text();
        let zname = self.stav.zmazane.get(&m).or(self.stav.zmazat.get(&m)).copied();
        if let Some(p) = zname {
            self.vratil_sa(meno, poradie, obal, p, teraz);
            return;
        }
        if let Some(n) = self.stav.nase.values_mut().find(|n| n.meno == meno) {
            if let Some(c) = &mut self.stav.cele {
                c.insert(m);
            }
            if poradie.cislo() < n.poradie {
                // server sa vrátil k staršiemu stavu (alebo náš zápis ešte nedošiel): zapíše sa znova
                n.potvrdeny = None;
                return;
            }
            let Ok(obsah) = self.kluce.otvor(&meno, poradie, obal) else {
                // neoverenému poradiu sa neverí, mohlo by zápis zablokovať navždy
                (n.potvrdeny, n.pokazene) = (None, true);
                return;
            };
            let h = odtlacok(&obsah);
            let nas_obal = n.caka.as_ref().is_some_and(|c| c.obal == obal);
            let kedy = n.potvrdeny.as_ref().filter(|p| p.0 == h).map(|p| p.1);
            let iny = !nas_obal && kedy.is_none() && odtlacok(&n.obsah) != h;
            if iny {
                n.novsi = Some(obsah);
            }
            // odoslaný obal došiel, iný s týmto poradím by server už odmietol
            n.caka = n.caka.take().filter(|c| c.poradie > poradie);
            (n.poradie, n.potvrdeny) = (poradie.cislo().max(n.poradie), Some((h, kedy.unwrap_or(teraz))));
            if iny {
                self.pise_iny(teraz);
            }
            return;
        }
        let znamy = self.stav.cudzie.get(&m);
        if let Some(c) = znamy.filter(|c| c.zmizol == Zmizol::Prevzaty && self.osirely(c)) {
            // náš starý záznam, ktorý sme už prevzali, je na serveri zase
            let p = c.posledny.poradie.cislo();
            self.vratil_sa(meno, poradie, obal, p, teraz);
            return;
        }
        // pokazený, podvrhnutý alebo starý záznam sa preskočí a platí to, čo máme
        match self.kluce.prijmi(znamy.map(|c| &c.posledny), &meno, poradie, obal) {
            Ok(Prijem::Novy(obsah, posledny)) => {
                let c = Cudzi { posledny, obsah, zmizol: Zmizol::Nie };
                let osirely = self.osirely(&c);
                self.stav.cudzie.insert(m.clone(), c);
                if osirely {
                    self.pise_iny(teraz);
                }
            }
            Ok(Prijem::Rovnaky) => {
                if let Some(c) = self.stav.cudzie.get_mut(&m).filter(|c| c.zmizol != Zmizol::Nie)
                    && let Ok(obsah) = self.kluce.otvor(&meno, poradie, obal)
                {
                    (c.obsah, c.zmizol) = (obsah, Zmizol::Nie);
                }
            }
            Ok(Prijem::Starsi) | Err(_) => {}
        }
        // len mená, ktoré poznáme: vymyslenými by server vedel zoznam nafúknuť bez konca
        if let Some(c) = self.stav.cele.as_mut().filter(|_| self.stav.cudzie.contains_key(&m)) {
            c.insert(m);
        }
    }

    /// Náš zmazaný záznam je na serveri zase: vrátil sa po obnove servera, alebo ho s vyšším poradím než posledné
    /// známe `p` znova zapísal niekto iný.
    fn vratil_sa(&mut self, meno: Meno, poradie: Poradie, obal: &str, p: u64, teraz: i64) {
        let iny = poradie.cislo() > p && self.kluce.otvor(&meno, poradie, obal).is_ok();
        self.stav.zmazat.insert(meno.text(), if iny { poradie.cislo() } else { p });
        if iny {
            self.pise_iny(teraz);
        }
    }

    fn zmizol(&mut self, meno: Meno) {
        let m = meno.text();
        // na serveri sa uvoľnilo miesto
        self.stav.plna_do = 0;
        self.zmazane(&m);
        if let Some(c) = &mut self.stav.cele {
            c.remove(&m);
        }
        if let Some(n) = self.stav.nase.values_mut().find(|n| n.meno == meno) {
            // server ho zmazal pre dlhé ticho; nahrá sa znova s vyšším poradím
            n.potvrdeny = None;
        } else if let Some(c) = self.stav.cudzie.get_mut(&m).filter(|c| c.zmizol == Zmizol::Nie) {
            c.zmizol = Zmizol::Ano;
        }
    }

    /// Po úplnom čítaní: čo neprišlo, na serveri nie je.
    fn vsetko_prislo(&mut self, teraz: i64) {
        let Some(cele) = self.stav.cele.take() else { return };
        (self.stav.uplne, self.stav.cele_od) = (teraz, 0);
        for (m, c) in &mut self.stav.cudzie {
            if c.zmizol == Zmizol::Nie && !cele.contains(m) {
                c.zmizol = Zmizol::Ano;
            }
        }
        for n in self.stav.nase.values_mut().filter(|n| !cele.contains(&n.meno.text())) {
            n.potvrdeny = None;
        }
    }

    fn zapis(
        &mut self,
        s: &mut dyn Sluzba,
        o: &mut dyn Okolie,
        teraz: i64,
        hned: bool,
    ) -> Result<Kolo, Kolo> {
        if teraz < self.stav.plna_do && self.stav.plna_do - teraz <= PLNA_S {
            self.zmaz_na_serveri(s, o, teraz)?;
            return Ok(Kolo::Plna);
        }
        for n in self.stav.nase.values_mut().filter(|n| n.pokazene) {
            let mut b = [0; 16];
            if o.nahoda(&mut b) {
                self.stav.zmazat.insert(n.meno.text(), n.poradie);
                (n.meno, n.caka, n.potvrdeny, n.pokazene) = (Meno::nove(b), None, None, false);
            }
        }
        let mut nazvy: Vec<String> = self.stav.nase.keys().cloned().collect();
        nazvy.retain(|nazov| self.priprav(nazov, o, teraz, hned));
        if !nazvy.is_empty() {
            // raz pre všetky: stav veľkej domácnosti má megabajty
            o.uloz(&self.stav);
        }
        for nazov in nazvy {
            let Some(n) = self.stav.nase.get(&nazov) else { continue };
            let Some(c) = n.caka.clone() else { continue };
            let mut v = self.volanie(Metoda::Put, format!("/zaznam/{}", n.meno.text()), Some(&c.obal));
            v.hlavicka = Some(("Poradie", c.poradie.cislo().to_string()));
            let odp = posli(s, o, &v);
            let Some(n) = self.stav.nase.get_mut(&nazov) else { continue };
            match odp.as_ref().map(|o| o.stav) {
                Some(200 | 201) => {
                    (n.potvrdeny, n.caka, n.odmietnuty) = (Some((c.obsah, teraz)), None, None);
                }
                Some(409) => {
                    // server má pod naším menom niečo iné: ďalšie kolo prečíta všetko a až potom sa píše
                    n.caka = None;
                    n.potvrdeny = None;
                    self.stav.od = 0;
                }
                Some(400 | 413) => {
                    n.caka = None;
                    n.odmietnuty = Some((c.obsah, teraz));
                }
                Some(507) => {
                    self.stav.plna_do = teraz + PLNA_S;
                    self.zmaz_na_serveri(s, o, teraz)?;
                    return Ok(Kolo::Plna);
                }
                _ => return Err(self.chyba(odp.as_ref(), teraz)),
            }
        }
        self.stav.plna_do = 0;
        self.zmaz_na_serveri(s, o, teraz)?;
        Ok(Kolo::Hotovo)
    }

    /// Záznam, ktorý sme chceli zmazať, na serveri už nie je.
    fn zmazane(&mut self, m: &str) {
        let Some(p) = self.stav.zmazat.remove(m) else { return };
        if self.stav.zmazane.len() < NAJVIAC_ZMAZANYCH || self.stav.zmazane.contains_key(m) {
            self.stav.zmazane.insert(m.into(), p);
        }
    }

    /// Mazanie ide až po zápisoch: keď sa záznam rozdelí na dva, údaje na serveri ani na chvíľu nechýbajú.
    fn zmaz_na_serveri(&mut self, s: &mut dyn Sluzba, o: &mut dyn Okolie, teraz: i64) -> Result<(), Kolo> {
        if !self.stav.prevziat.is_empty() {
            return Ok(());
        }
        for m in self.stav.zmazat.keys().cloned().collect::<Vec<_>>() {
            let odp = posli(s, o, &self.volanie(Metoda::Delete, format!("/zaznam/{m}"), None));
            match odp.as_ref().map(|o| o.stav) {
                Some(200 | 204) => {
                    self.stav.plna_do = 0;
                    self.zmazane(&m);
                }
                _ => return Err(self.chyba(odp.as_ref(), teraz)),
            }
        }
        Ok(())
    }

    /// Je čo odoslať? Ak treba, zašifruje nový obal.
    fn priprav(&mut self, nazov: &str, o: &mut dyn Okolie, teraz: i64, hned: bool) -> bool {
        let Some(n) = self.stav.nase.get_mut(nazov) else { return false };
        if n.novsi.is_some() {
            return false;
        }
        if n.caka.is_some() {
            return true;
        }
        if !n.treba(teraz, hned) {
            return false;
        }
        let mut nonce = [0; 12];
        // podľa času, aby poradie rástlo aj po obnove počítača a servera naraz; inak by ostatní nový obsah odmietli
        let dalsie = (n.poradie + 1).max(u64::try_from(teraz).unwrap_or(0));
        let Some(poradie) = Poradie::nove(dalsie).filter(|_| o.nahoda(&mut nonce)) else {
            return false;
        };
        let Ok(obal) = self.kluce.zasifruj(&n.meno, poradie, nonce, &n.obsah) else { return false };
        n.poradie = poradie.cislo();
        n.caka = Some(Caka { poradie, obal, obsah: odtlacok(&n.obsah) });
        true
    }
}

impl Stav {
    /// Text na uloženie v priečinku programu. Tajomstvo v ňom nie je, obsah záznamov áno.
    pub fn zapis(&self) -> String {
        let t = |x: &str| Json::Text(x.into());
        let volitelny = |x: &Option<String>| x.as_deref().map_or(Json::Null, t);
        let n = |x: i64| Json::Cislo(x.to_string());
        let u = |x: u64| Json::Cislo(x.to_string());
        let mena = |m: &BTreeMap<String, u64>| {
            Json::Pole(m.iter().map(|(m, p)| objekt([("meno", t(m)), ("poradie", u(*p))])).collect())
        };
        let nase = self.nase.iter().map(|(nazov, x)| {
            objekt([
                ("nazov", t(nazov)),
                ("meno", t(&x.meno.text())),
                ("poradie", u(x.poradie)),
                ("obsah", t(&x.obsah)),
                (
                    "caka",
                    x.caka.as_ref().map_or(Json::Null, |c| {
                        objekt([
                            ("poradie", u(c.poradie.cislo())),
                            ("obal", t(&c.obal)),
                            ("obsah", t(&c.obsah)),
                        ])
                    }),
                ),
                ("potvrdeny", x.potvrdeny.as_ref().map_or(Json::Null, |p| t(&p.0))),
                ("kedy", x.potvrdeny.as_ref().map_or(Json::Null, |p| n(p.1))),
                ("odstup", n(x.odstup_s)),
                ("novsi", volitelny(&x.novsi)),
                ("odmietnuty", x.odmietnuty.as_ref().map_or(Json::Null, |p| t(&p.0))),
                ("odmietnuty_kedy", x.odmietnuty.as_ref().map_or(Json::Null, |p| n(p.1))),
            ])
        });
        let cudzie = self.cudzie.iter().map(|(meno, c)| {
            objekt([
                ("meno", t(meno)),
                ("poradie", u(c.posledny.poradie.cislo())),
                ("odtlacok", t(&c.posledny.odtlacok.iter().map(|b| format!("{b:02x}")).collect::<String>())),
                ("format", t(&c.posledny.format)),
                ("program", volitelny(&c.posledny.program)),
                ("zariadenie", volitelny(&c.posledny.zariadenie)),
                ("obsah", t(&c.obsah)),
                ("zmizol", u(c.zmizol as u64)),
            ])
        });
        objekt([
            ("format", t(FORMAT)),
            ("verzia", u(1)),
            ("zariadenie", t(&self.zariadenie)),
            ("od", u(self.od)),
            ("cele", self.cele.is_some().into()),
            ("zastavene", self.zastavene.map_or(Json::Null, |z| u(z as u64))),
            ("zastavene_od", n(self.zastavene_od)),
            ("cakaj_do", n(self.cakaj_do)),
            ("plna_do", n(self.plna_do)),
            ("neuspechov", u(self.neuspechov.into())),
            ("uplne", n(self.uplne)),
            ("cudzi_zapis", n(self.cudzi_zapis)),
            ("usadene", self.usadene.into()),
            ("kopia", self.kopia.into()),
            ("zmazat", mena(&self.zmazat)),
            ("zmazane", mena(&self.zmazane)),
            (
                "prevziat",
                Json::Pole(
                    self.prevziat
                        .iter()
                        .map(|(nazov, obsah)| objekt([("nazov", t(nazov)), ("obsah", t(obsah))]))
                        .collect(),
                ),
            ),
            ("nase", Json::Pole(nase.collect())),
            ("cudzie", Json::Pole(cudzie.collect())),
        ])
        .zapis()
    }

    /// Prečíta [`Stav::zapis`]; pokazený súbor je `None` a program začne odznova s novými menami záznamov.
    pub fn citaj(t: &str) -> Option<Stav> {
        let j = json::rozober(t.as_bytes()).ok()?;
        let text = |j: &Json, k: &str| j.kluc(k).and_then(Json::text);
        let cislo = |j: &Json, k: &str| j.kluc(k).and_then(Json::cele);
        let cas = |j: &Json, k: &str| j.kluc(k).and_then(Json::cele_so_znamienkom);
        let mena = |k: &str| {
            j.kluc(k).filter(|p| matches!(p, Json::Pole(_))).map(|p| {
                p.prvky().into_iter().filter_map(|x| text(x, "meno").zip(cislo(x, "poradie"))).collect()
            })
        };
        if text(&j, "format")? != FORMAT || cislo(&j, "verzia")? != 1 {
            return None;
        }
        // prerušené čítanie všetkého sa po novom spustení začne odznova
        let ano = |k: &str| j.kluc(k).and_then(Json::logicka).unwrap_or(false);
        let cele = ano("cele");
        let mut s = Stav {
            zariadenie: text(&j, "zariadenie").unwrap_or_default(),
            od: if cele { 0 } else { cislo(&j, "od")? },
            zmazat: mena("zmazat").unwrap_or_default(),
            zmazane: mena("zmazane").unwrap_or_default(),
            uplne: cas(&j, "uplne")?,
            cudzi_zapis: cas(&j, "cudzi_zapis").unwrap_or(0),
            usadene: ano("usadene"),
            kopia: ano("kopia"),
            prevziat: j
                .kluc("prevziat")
                .map(|p| {
                    p.prvky().into_iter().filter_map(|x| text(x, "nazov").zip(text(x, "obsah"))).collect()
                })
                .unwrap_or_default(),
            zastavene: match cislo(&j, "zastavene") {
                Some(0) => Some(Zastavene::Neznama),
                Some(_) => Some(Zastavene::Zrusena),
                None => None,
            },
            zastavene_od: cas(&j, "zastavene_od").unwrap_or(0),
            cakaj_do: cas(&j, "cakaj_do")?,
            plna_do: cas(&j, "plna_do")?,
            neuspechov: u32::try_from(cislo(&j, "neuspechov")?).ok()?,
            ..Stav::default()
        };
        for x in j.kluc("nase")?.prvky() {
            let caka = x.kluc("caka").filter(|c| matches!(c, Json::Objekt(_)));
            let nas = Nas {
                meno: Meno::z_textu(&text(x, "meno")?)?,
                poradie: cislo(x, "poradie")?,
                obsah: text(x, "obsah")?,
                caka: match caka {
                    None => None,
                    Some(c) => Some(Caka {
                        poradie: Poradie::nove(cislo(c, "poradie")?)?,
                        obal: text(c, "obal")?,
                        obsah: text(c, "obsah")?,
                    }),
                },
                potvrdeny: text(x, "potvrdeny").zip(cas(x, "kedy")),
                odstup_s: cas(x, "odstup")?,
                novsi: text(x, "novsi"),
                odmietnuty: text(x, "odmietnuty").zip(cas(x, "odmietnuty_kedy")),
                pokazene: false,
            };
            s.nase.insert(text(x, "nazov")?, nas);
        }
        for x in j.kluc("cudzie")?.prvky() {
            let h = text(x, "odtlacok")?;
            let posledny = Posledny {
                poradie: Poradie::nove(cislo(x, "poradie")?)?,
                odtlacok: h
                    .as_bytes()
                    .chunks(2)
                    .map(|b| u8::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok())
                    .collect::<Option<_>>()?,
                format: text(x, "format")?,
                program: text(x, "program"),
                zariadenie: text(x, "zariadenie"),
            };
            let zmizol = match cislo(x, "zmizol")? {
                0 => Zmizol::Nie,
                1 => Zmizol::Ano,
                _ => Zmizol::Prevzaty,
            };
            s.cudzie.insert(text(x, "meno")?, Cudzi { posledny, obsah: text(x, "obsah")?, zmizol });
        }
        Some(s)
    }
}

fn objekt<const N: usize>(p: [(&str, Json); N]) -> Json {
    Json::Objekt(p.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Zápis alebo zmazanie; krátky súbeh na serveri sa zopakuje tým istým volaním.
fn posli(s: &mut dyn Sluzba, o: &mut dyn Okolie, v: &Volanie<'_>) -> Option<Odpoved> {
    let mut odp = s.volaj(v);
    for _ in 0..HNED_ZNOVA {
        let kratko =
            |x: &&Odpoved| x.stav == 503 && x.pockaj_s.is_some_and(|p| (0..=HNED_ZNOVA_S).contains(&p));
        let Some(p) = odp.as_ref().filter(kratko).and_then(|x| x.pockaj_s) else { break };
        o.pockaj(p);
        odp = s.volaj(v);
    }
    odp
}

impl Nas {
    /// Má sa zapísať? Pripravený obal vždy, inak nový obsah po odstupe a občas aj ten istý.
    fn treba(&self, teraz: i64, hned: bool) -> bool {
        if self.novsi.is_some() || self.caka.is_some() {
            return self.novsi.is_none();
        }
        let h = odtlacok(&self.obsah);
        let treba = match &self.potvrdeny {
            None => true,
            // potvrdenie z budúcnosti: hodiny boli zle, obnovenie by sa odložilo aj o mesiace
            Some((p, kedy)) if *p == h => teraz - kedy > OBNOV_PO_S || *kedy - teraz > DEN_S,
            Some((_, kedy)) => hned || teraz - kedy >= self.odstup_s || *kedy > teraz,
        };
        let nedavno = |o: &(String, i64)| o.0 == h && (0..DEN_S).contains(&(teraz - o.1));
        treba && !self.odmietnuty.as_ref().is_some_and(nedavno)
    }

    /// Server má presne tento obsah.
    fn potvrdeny(&self) -> bool {
        self.potvrdeny.as_ref().is_some_and(|p| p.0 == odtlacok(&self.obsah))
    }

    /// Server presne tento obsah odmietol.
    fn odmietnute(&self) -> bool {
        self.odmietnuty.as_ref().is_some_and(|p| p.0 == odtlacok(&self.obsah))
    }
}

impl Strana {
    /// Celá strana musí byť čitateľná, inak sa nepoužije nič z nej.
    fn citaj(t: &str) -> Option<Strana> {
        let j = json::rozober(t.as_bytes()).ok()?;
        let cislo = |j: &Json, k: &str| j.kluc(k).and_then(Json::cele);
        let ano = |k: &str| j.kluc(k).and_then(Json::logicka).unwrap_or(false);
        let pole = |k: &str| j.kluc(k).map(Json::prvky).unwrap_or_default();
        let meno = |z: &Json| Meno::z_textu(&z.kluc("meno")?.text()?);
        let mut zmeny = Vec::new();
        for z in pole("zaznamy") {
            let poradie = Poradie::nove(cislo(z, "poradie")?)?;
            zmeny.push((cislo(z, "cislo")?, meno(z)?, Some((poradie, z.kluc("obal")?.text()?))));
        }
        for z in pole("zmazane") {
            zmeny.push((cislo(z, "cislo")?, meno(z)?, None));
        }
        zmeny.sort_by_key(|z| z.0);
        Some(Strana {
            zmeny,
            cislo: cislo(&j, "cislo")?,
            dalsie: ano("dalsie"),
            nacitaj_vsetko: ano("nacitaj_vsetko"),
        })
    }
}
