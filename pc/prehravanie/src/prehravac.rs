// SPDX-License-Identifier: Apache-2.0
//! **Slučka prehrávača:** spája jadro prehrávania ORCHIDEY (`media::prehravanie` – kontajner, dekódovanie zvuku,
//! hodiny zo zvukovej karty, výber snímky) so zvukom, dekodérom videa a obrazom.
//!
//! Slučka sama nečaká a nepozná systém: [`Slucka::krok`] urobí, čo je práve na rade, a povie, dokedy sa môže spať
//! ([`Cakanie`]). Pri pozastavení sa nespí na čas, ale až do udalosti, takže program vtedy nič neberie.
//!
//! Časy `t` sú nanosekundy tých istých hodín, akými zvuková karta označuje svoje meranie.

use crate::vystup::{ChybaZvuku, Dekoder, ObrazoveTitulky, Platno, Prud, Ukazovany, Zvukovka};
pub use hlasitost::Hlasitost;
use kapitoly::Kapitoly;
use krok::{KoniecUseku, Krok};
use lyra_ladenie::film::Ovladanie;
use lyra_ladenie::hudba::ZvukHudby;
use nadvazanie::{Nadvazanie, Nasledujuca};
use orchidea_media::kontajner::{Kontajner, Posun};
use orchidea_media::prehravanie::{Prehravanie, VolbyPrehravania};
use orchidea_media::r5::{Obnova, SchopnostiHdmi, TokVidea, ZvukHdmi};
use orchidea_media::stopa::{DruhStopy, Stopa};
use orchidea_media::titulky::Titulok;
use snimky::OBNOVA_NS;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use strata::Straty;
use titulky::StopaTitulkov;
use vopred::Vopred;
use zdrzania::{Dovod, Praca, Usek, Vynechanie, Zdrzania};
use zive::Zive;

mod hlasitost;
pub mod kapitoly;
mod krok;
pub mod nadvazanie;
mod snimky;
mod strata;
mod teletext;
pub mod titulky;
mod vopred;
pub mod zdrzania;
mod zive;

const MS: i64 = 1_000_000;
/// Ako často sa pýtať zvukovej karty na čas, keď už hodiny bežia.
const MERANIE_NS: i64 = 100 * MS;
/// Ako často zistiť, či používateľ nezmenil zvukový výstup.
const KONTROLA_VYSTUPU_NS: i64 = 2_000 * MS;
/// Zvuk sa rozbehne, až keď je v zásobníku aspoň toľko, alebo po takejto dobe.
const ZASOBA_NA_ZACIATOK_MS: u64 = 200;
const NAJDLHSI_ROZBEH_NS: i64 = 1_000 * MS;
/// Obraz stojí dlhšie, než trvá aj najpomalší film: niečo chýba.
const STOJACI_OBRAZ_NS: i64 = 400 * MS;
/// Živý prúd nemá nové údaje: skúsiť znova.
const CAKANIE_NA_UDAJE: Duration = Duration::from_millis(50);
/// Toľko chýb čítania za sebou už nie je poškodené miesto, ale nečitateľný súbor.
const NAJVIAC_CHYB: u32 = 500;
/// Najväčší posun zvuku a titulkov, ktorý si človek môže zvoliť.
const NAJVIAC_POSUN_ZVUKU_NS: i64 = 2_000 * MS;
const NAJVIAC_POSUN_TITULKOV_NS: i64 = 60_000 * MS;

/// Otvorí zdroj od začiatku; volá sa aj pri zmene zvukového výstupu alebo stopy. Číslo = stopa zvuku, ktorú si človek
/// vybral: stanice majú každý jazyk vo vlastnom prúde a zdroj musí otvoriť ten správny.
pub type Zdroj = Box<dyn Fn(Option<usize>) -> Result<Box<dyn Kontajner>, NejdeOtvorit> + Send>;

/// Titulky k stope zvuku s daným indexom: `Some(None)` = žiadne, `None` = nechať, ako sú.
pub type TitulkyKZvuku = Box<dyn Fn(&[Stopa], Option<usize>) -> Option<Option<usize>> + Send>;

/// Prečo sa zdroj nedá otvoriť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NejdeOtvorit {
    /// veta pre človeka
    pub text: String,
    /// ďalší pokus má zmysel (výpadok siete áno, odmietnutý účet nie)
    pub znova: bool,
}

impl<T: Into<String>> From<T> for NejdeOtvorit {
    fn from(t: T) -> Self {
        Self { text: t.into(), znova: true }
    }
}
/// Vyrobí dekodér videa pre daný tok. Druhé číslo = koľko dekodérov už pri tomto diele zlyhalo (najprv grafická
/// karta, potom procesor); chyba = ďalší nie je.
pub type VyrobaDekodera<D> = Box<dyn FnMut(TokVidea, u32) -> Result<D, String>>;

/// Odkiaľ dielo je a čo si k nemu slučka môže dovoliť.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Povod {
    /// Súbor na disku: smie sa otvoriť aj druhýkrát, kým sa z neho hrá.
    #[default]
    Subor,
    /// Film alebo relácia zo siete: vždy len jedno spojenie.
    Siet,
    /// Živá stanica: jedno spojenie, bez posunu a bez konca.
    Zive,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Faza {
    #[default]
    Nic,
    Nacitava,
    Hra,
    Pozastavene,
    Skoncene,
    Chyba(String),
}

/// Čo môže program od bežiaceho prehrávača chcieť.
#[derive(Debug, Clone, PartialEq)]
pub enum Prikaz {
    Pozastav(bool),
    /// od začiatku diela
    Posun(i64),
    /// dopredu alebo dozadu
    PosunO(i64),
    /// pozastaviť a posunúť o toľko snímok
    Krok(i32),
    /// zahrať úsek (od, do) a na jeho konci pozastaviť
    Usek(i64, i64),
    /// po pozastavení späť na živé vysielanie
    Nazivo,
    Hlasitost(Hlasitost),
    /// označenie výstupu zvuku, `None` = predvolený
    Vystup(Option<String>),
    /// index stopy zvuku
    Zvuk(usize),
    /// index stopy titulkov alebo žiadne
    Titulky(Option<usize>),
    /// zvuk o toľko neskôr (kladné) alebo skôr
    PosunZvuku(i64),
    PosunTitulkov(i64),
    /// orezávať čierne pruhy, ktoré sú súčasťou obrazu
    Orezat(bool),
    /// vyrovnanie hlasitosti a ladenie hudby
    ZvukHudby(ZvukHudby),
    /// odpoveď na [`Stav::ziadost_dalsej`]; `None` = po tomto diele nič
    Dalsia(Option<Nasledujuca>),
    /// rad skladieb sa zmenil: pripravená skladba možno už neplatí, alebo nejaká pribudla
    DalsiaZnova,
    /// po tomto diele skončiť, aj keď je ďalšie pripravené
    BezDalsej,
    /// ohlásiť stav aj bez zmeny
    Stav,
    /// vytvoriť obraz znova, akoby zmizla grafická karta (skúška)
    ObnovObraz,
    Koniec,
}

impl Prikaz {
    /// Musí sa posun poslaný pred ním urobiť skôr? Posuny za sebou sa inak zlúčia do posledného.
    pub fn zavisi_od_miesta(&self) -> bool {
        matches!(self, Self::Krok(_) | Self::Usek(..) | Self::Nazivo | Self::Zvuk(_) | Self::Pozastav(_))
    }
}

/// Čo o prehrávaní vie povedať slučka.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stav {
    pub faza: Faza,
    /// od začiatku diela
    pub poloha_ns: i64,
    pub trvanie_ns: Option<i64>,
    /// pri pozastavení presný začiatok ukázanej snímky
    pub snimka_ns: Option<i64>,
    pub stopy: Vec<Stopa>,
    pub kapitoly: Arc<Kapitoly>,
    /// index hrajúcej stopy zvuku
    pub zvuk: Option<usize>,
    pub video: Option<usize>,
    /// index zvolenej stopy titulkov
    pub titulky: Option<usize>,
    /// najbližšie textové titulky, časy od začiatku diela (už aj s posunom)
    pub texty: Vec<Titulok>,
    /// o koľko neskôr (kladné) alebo skôr ide zvuk a titulky
    pub posun_zvuku_ns: i64,
    pub posun_titulkov_ns: i64,
    /// Hrá sa, ale niečo chýba (obraz, zvuk).
    pub upozornenie: Option<String>,
    /// koľký raz sa slučka pokúša stanicu otvoriť; 1 = prvýkrát alebo bez prerušenia
    pub pokus: u32,
    /// živá stanica: o koľko je obraz kvôli pozastaveniu za vysielaním; `None` = nie je to živá stanica
    pub pozadu_ns: Option<i64>,
    pub pocty: Pocty,
    /// kde a prečo obraz naposledy niečo vynechal, najnovšie na konci
    pub vynechania: Vec<Vynechanie>,
    /// kde a prečo naposledy stíchol zvuk
    pub prerusenia: Vec<Vynechanie>,
    /// po chybe má zmysel skúsiť to znova
    pub da_sa_znova: bool,
    pub praca: Praca,
    /// aký obraz sa ukazuje (rozmer, bity, HDR); kým žiadny nebol, `None`
    pub obraz: Option<Ukazovany>,
    /// obraz dekóduje grafická karta, nie procesor
    pub dekoduje_karta: bool,
    /// číslo hrajúcej skladby ([`Nasledujuca::cislo`]); zmení sa presne vtedy, keď ďalšia zaznie
    pub dielo: u64,
    /// každé nové číslo znamená: slučka chce vedieť, čo má hrať potom ([`Prikaz::Dalsia`])
    pub ziadost_dalsej: u32,
    /// nameraný tón A hrajúcej skladby v Hz
    pub ton_a: Option<f32>,
    /// prečo film z grafickej karty prevzal procesor; výsledok skúšky karty potom treba zabudnúť a zopakovať
    pub karta_zlyhala: Option<String>,
}

impl Stav {
    /// Zmenilo sa oproti predošlému niečo okrem plynutia času?
    pub fn ine(&self, a: &Self) -> bool {
        let b = self;
        a.faza != b.faza
            || (a.zvuk, a.video, a.trvanie_ns, a.stopy.len())
                != (b.zvuk, b.video, b.trvanie_ns, b.stopy.len())
            || (a.titulky, a.snimka_ns) != (b.titulky, b.snimka_ns)
            || (&a.upozornenie, a.pokus) != (&b.upozornenie, b.pokus)
            || (a.dielo, a.ziadost_dalsej, a.ton_a) != (b.dielo, b.ziadost_dalsej, b.ton_a)
            // skončený titulok zo zoznamu len zmizne; nové treba poslať stránke
            || b.texty.iter().any(|t| !a.texty.contains(t))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pocty {
    pub zobrazenych: u64,
    /// snímky filmu, ktoré sa neukázali
    pub vynechanych: u64,
    /// koľkokrát sa hodiny museli nastaviť skokom
    pub skokov_hodin: u64,
    /// koľkokrát zvuk nestihol prísť načas
    pub podteceni: u32,
    /// priemerné trvanie dekódovania jedného paketu a kreslenia jednej snímky v mikrosekundách
    pub dekodovanie_us: u64,
    pub kreslenie_us: u64,
    /// koľkokrát obrazovka ešte nemohla prevziať snímku, lebo nedokreslila predošlé
    pub neprijatych: u32,
    /// koľkokrát sa obraz vytvoril znova, lebo grafická karta zmizla
    pub obnov_obrazu: u32,
}

/// Dokedy môže vlákno spať.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cakanie {
    /// najneskorší ďalší krok; `None` = až keď niečo príde
    pub najviac: Option<Duration>,
    /// Zobudiť tak, aby sa dala stihnúť prvá obnova obrazovky od tohto času, a dať kroku jej čas; `i64::MIN` = hneď
    /// najbližšia, `None` = netreba.
    pub obnovy: Option<i64>,
}

struct Beh<D: Dekoder> {
    p: Prehravanie,
    dekoder: Option<D>,
    snimky: HashMap<u64, D::Snimka>,
    /// čas zobrazenia snímok, ktoré sú v dekodéri alebo čakajú
    casy: HashMap<u64, i64>,
    /// najneskorší čas snímky, ktorú už dostal dekodér
    poslane_ns: Option<i64>,
    /// medzi snímkami na ceste chýbajú tie, ktoré dekodér pri nestíhaní vynechal
    riedke: bool,
    /// dekodér má budiť slučku po každom pakete
    ponahla: bool,
    /// čas poslednej ukázanej snímky a trvanie jednej snímky, keď je už známe
    ukazana_ns: Option<i64>,
    /// kedy na hodinách sa ukázala
    ukazana_o: Option<i64>,
    /// obnova obrazovky, pre ktorú sa naposledy vyberala snímka, a tá pred ňou
    obnovene_ns: Option<i64>,
    pred_vyberom_ns: Option<i64>,
    perioda_ns: i64,
    /// odkedy ukázané snímky meškajú za zvukom
    meska_od: Option<i64>,
    trvanie_snimky: Option<i64>,
    /// kedy (na časovej osi média) sa má ukázať druhé pole prekladaného obrazu
    druhe_pole_ns: Option<i64>,
    /// pakety videa sa zahadzujú po najbližšiu kľúčovú snímku, ktorá sa ešte stihne
    po_kluc: bool,
    /// dekodér už vie, že ďalší paket nepríde
    koniec_videa: bool,
    /// po začiatku alebo posune ešte nebolo vidno snímku
    caka_prvu: bool,
    prud: Option<Box<dyn Prud>>,
    frekvencia: u32,
    /// zvuk z jadra a koľko rámcov z neho už zariadenie má
    blok: Option<(ZvukHdmi, usize)>,
    /// od ktorého rámca prúdu sa píše toto dielo a ktorým sa naozaj začína; medzi nimi zaznie koniec predošlej
    /// skladby, ktorý ešte držala úprava zvuku
    zapis_od: u64,
    pred_ramcov: u64,
    /// koľko rámcov z nábehu úpravy zvuku sa ešte nemá hrať (`None` = ešte nevydala nič) a koľko ich bolo spolu
    preskocit: Option<usize>,
    preskocene: usize,
    /// za koncom diela sa už dohralo aj to, čo držala úprava zvuku
    vyprazdnene: bool,
    zvuk_dohral: bool,
    /// rámce zapísané od začiatku alebo posunu, kedy prišli prvé a či už znejú
    zapisanych: u64,
    prve_ramce_ns: Option<i64>,
    znie: bool,
    /// prerušenia tohto prúdu, ktoré sú už zapísané
    prerusil_sa: u32,
    dopln_o: i64,
    merat_o: i64,
    /// kde sa hrá, kým hodiny nebežia (časová os média)
    ciel_ns: i64,
    titulky: Option<StopaTitulkov>,
    vopred: Option<Vopred>,
    chyb: u32,
    upozornenie: Option<String>,
    kapitoly: Arc<Kapitoly>,
}

pub struct Slucka<D: Dekoder, P> {
    zdroj: Zdroj,
    zvukovka: Box<dyn Zvukovka>,
    vyroba: VyrobaDekodera<D>,
    platno: P,
    volby: VolbyPrehravania,
    beh: Option<Beh<D>>,
    pauza: bool,
    hlasitost: Hlasitost,
    /// vyrovnanie a zosilnenie nad 100 %; kým netreba, zvuk sa nemení a nič nepočíta
    uprava: Arc<Ovladanie>,
    /// zvolená stopa titulkov; platí aj po novom otvorení zdroja
    titulky: Option<usize>,
    titulky_same: Option<TitulkyKZvuku>,
    /// pri najbližšom otvorení zdroja sa titulky vyberú samy: na začiatku a po zmene zvuku
    vybrat_titulky: bool,
    posun_titulkov_ns: i64,
    povod: Povod,
    faza: Faza,
    krok: Krok,
    /// koniec úseku, na ktorom sa má pozastaviť
    zastav_na: Option<KoniecUseku>,
    pocty: Pocty,
    /// koľko dekodérov videa zlyhalo
    zlyhalo: u32,
    /// dokedy sa dekóduje menej snímok
    ubrat_do: i64,
    /// dovtedy obraz dobieha zmenený posun zvuku, nie je to pomalý dekodér
    dobieha_do: i64,
    zdrzania: Zdrzania,
    straty: Straty,
    zive: Zive,
    nadvazanie: Nadvazanie<D>,
    /// prečo sa hrá bez obrazu, hoci ho dielo má
    bez_obrazu: Option<String>,
    da_sa_znova: bool,
    kontrola_vystupu_o: i64,
    /// kedy sa zvuk naposledy otváral znova – dve poruchy tesne po sebe znamenajú pokračovať bez neho
    znova_ns: Option<i64>,
}

/// Výstup, ktorý neprijme nič: jadro potom hrá obraz podľa hodín počítača.
fn bez_zvuku() -> SchopnostiHdmi {
    SchopnostiHdmi {
        formaty: Vec::new(),
        max_kanalov: 0,
        frekvencie: Vec::new(),
        max_bitov: 0,
        ..SchopnostiHdmi::default()
    }
}

fn za(ns: i64) -> Duration {
    Duration::from_nanos(ns.max(0).unsigned_abs())
}

impl<D: Dekoder, P: Platno<D::Snimka>> Slucka<D, P> {
    pub fn nova(
        zdroj: Zdroj,
        zvukovka: Box<dyn Zvukovka>,
        vyroba: VyrobaDekodera<D>,
        platno: P,
        volby: VolbyPrehravania,
    ) -> Self {
        Self {
            zdroj,
            zvukovka,
            vyroba,
            platno,
            volby,
            beh: None,
            pauza: false,
            hlasitost: Hlasitost::default(),
            uprava: Arc::default(),
            titulky: None,
            titulky_same: None,
            vybrat_titulky: true,
            posun_titulkov_ns: 0,
            povod: Povod::Subor,
            faza: Faza::Nacitava,
            krok: Krok::default(),
            zastav_na: None,
            pocty: Pocty::default(),
            zlyhalo: 0,
            ubrat_do: 0,
            dobieha_do: 0,
            zdrzania: Zdrzania::default(),
            straty: Straty::default(),
            zive: Zive::default(),
            nadvazanie: Nadvazanie::default(),
            bez_obrazu: None,
            da_sa_znova: false,
            kontrola_vystupu_o: 0,
            znova_ns: None,
        }
    }

    pub fn platno(&mut self) -> &mut P {
        &mut self.platno
    }

    /// Čím sa titulky vyberú samy. Výber človeka platí, kým nezmení zvuk (rovnako ako na krabičkách).
    pub fn nastav_titulky_same(&mut self, vyber: TitulkyKZvuku) {
        self.titulky_same = Some(vyber);
    }

    /// Otvorí zdroj a začne hrať od `od_ns` (od začiatku diela).
    pub fn zacni(&mut self, od_ns: i64, t: i64) {
        self.faza = Faza::Nacitava;
        self.kontrola_vystupu_o = t + KONTROLA_VYSTUPU_NS;
        self.zdrzania.rozbeh(t);
        if let Err(e) = self.postav(od_ns, true) {
            self.zlyhaj(e);
        }
    }

    fn zlyhaj(&mut self, e: Porucha) {
        self.beh = None;
        self.da_sa_znova = matches!(e, Porucha::Zdroj(_));
        self.faza = match e {
            Porucha::Zdroj(_) if self.zive.skusi_znova() => Faza::Nacitava,
            Porucha::Zdroj(e) | Porucha::Trvala(e) => Faza::Chyba(e),
        };
    }

    fn postav(&mut self, od_ns: i64, so_zvukom: bool) -> Result<(), Porucha> {
        // najprv zavrieť doterajšie: zdroj smie mať len jedno spojenie
        self.zabudni_dalsiu();
        self.beh = None;
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        let k = (self.zdroj)(self.volby.stopa_zvuku)
            .map_err(|e| if e.znova { Porucha::Zdroj(e.text) } else { Porucha::Trvala(e.text) })?;
        let ma_video = k.stopy().iter().any(|s| s.druh == DruhStopy::Video);
        let mut upozornenie = None;
        let schopnosti = if so_zvukom {
            match self.zvukovka.najdi() {
                Ok(s) => self.schopnosti_pre_hudbu(s),
                Err(e) if ma_video => {
                    upozornenie = Some(e.to_string());
                    bez_zvuku()
                }
                Err(e) => return Err(Porucha::Trvala(e.to_string())),
            }
        } else {
            bez_zvuku()
        };
        let mut volby = self.volby.clone();
        if let Some(e) = &self.bez_obrazu {
            // stopa, ktorá neexistuje: jadro potom hrá len zvuk a na obraz nečaká
            volby.stopa_videa = Some(usize::MAX);
            upozornenie = Some(e.clone());
        }
        let zo_suboru = k.kapitoly().to_vec();
        let mut p = Prehravanie::otvor(k, &schopnosti, &volby).map_err(|e| Porucha::Zdroj(e.to_string()))?;
        self.nadvazanie.schopnosti = schopnosti;
        if !self.uprava_hudby(&mut p) {
            self.hlasitost.uprav(&mut p, &self.uprava);
        }
        let mut dekoder = None;
        if let Some(v) = &p.info().video {
            match (self.vyroba)(v.tok, self.zlyhalo) {
                Ok(d) => dekoder = Some(d),
                Err(e) if p.info().zvuk.is_some() => {
                    drop(p);
                    self.bez_obrazu = Some(e);
                    return self.postav(od_ns, so_zvukom);
                }
                Err(e) => return Err(Porucha::Trvala(e)),
            }
        } else if ma_video && self.bez_obrazu.is_none() {
            upozornenie = p.info().chyba_videa.clone();
        }
        let mut prud = None;
        if let Some(z) = &p.info().zvuk {
            match self.zvukovka.otvor(&z.nastavenie) {
                Ok(o) => prud = Some(o),
                Err(e) if dekoder.is_some() => {
                    drop(p);
                    self.postav(od_ns, false)?;
                    if let Some(b) = &mut self.beh {
                        b.upozornenie = Some(e.to_string());
                    }
                    return Ok(());
                }
                Err(e) => return Err(Porucha::Trvala(e.to_string())),
            }
        } else if let Some(e) = &p.info().chyba_zvuku
            && upozornenie.is_none()
            && so_zvukom
        {
            upozornenie = Some(e.clone());
        }
        let zaciatok = p.info().zaciatok_ns.unwrap_or(0);
        if self.pauza {
            p.pauza(0);
        }
        let mut b = Beh::nove(p, dekoder, upozornenie);
        (b.prud, b.kapitoly) = (prud, Arc::new(Kapitoly::nove(&zo_suboru, zaciatok, b.p.info().trvanie_ns)));
        if let Some(vyber) = self.titulky_same.as_ref().filter(|_| self.vybrat_titulky) {
            let stopy = b.p.stopy();
            // bez zvukového výstupu platí stopa, ktorá by hrala
            let zvuky = || stopy.iter().enumerate().filter(|(_, s)| s.druh == DruhStopy::Zvuk);
            let hrala_by = || zvuky().find(|(_, s)| s.predvolena).or_else(|| zvuky().next()).map(|(i, _)| i);
            let zvuk = b.p.info().zvuk.as_ref().map(|z| z.stopa).or(self.volby.stopa_zvuku).or_else(hrala_by);
            self.titulky = vyber(stopy, zvuk).unwrap_or(self.titulky);
        }
        self.vybrat_titulky = false;
        b.vyber_titulky(self.titulky);
        if let Some(s) = &mut b.prud {
            let nastav = s.hlasitost(self.hlasitost.zisk).and_then(|()| s.pauza(self.pauza));
            nastav.map_err(|e| Porucha::Trvala(e.to_string()))?;
        }
        // v živom vysielaní sa posunúť nedá, nové spojenie začne tým, čo ide teraz
        if od_ns > 0 && !self.zive.zivo {
            b.posun(zaciatok.saturating_add(od_ns)).map_err(Porucha::Zdroj)?;
        }
        self.zive.otvorene();
        self.beh = Some(b);
        self.priprav_vopred(od_ns);
        Ok(())
    }

    /// Urobí, čo je na rade. `obnova` = najbližšia obnova obrazovky, ktorú ešte možno stihnúť; `None`, keď vlákno
    /// zobudilo niečo iné.
    pub fn krok(&mut self, t: i64, obnova: Option<Obnova>) -> Cakanie {
        self.zdrzania.krokov += 1;
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        if self.faza == Faza::Skoncene {
            return Cakanie::default();
        }
        if t >= self.kontrola_vystupu_o && !self.pauza {
            self.kontrola_vystupu_o = t + KONTROLA_VYSTUPU_NS;
            if self.zdrzania.meraj(Usek::Zvuk, || self.zvukovka.zmenila_sa()) {
                self.znova(t, true);
            }
        }
        self.over_dalsiu(t);
        // strata karty pokazí aj dekodér, ten za to nemôže
        if self.over_kartu(t) {
            if let Some(b) = &self.beh
                && b.dekoder.as_ref().is_some_and(|d| d.zlyhal().is_some())
            {
                let so_zvukom = b.prud.is_some();
                self.zlyhalo += 1;
                if self.zive.zivo {
                    // spojenie so stanicou netreba otvárať znova
                    self.novy_dekoder(t);
                } else {
                    self.znova(t, so_zvukom);
                }
            }
            if let Err(e) = self.krok_videa(t, obnova)
                && !self.platno.zmizla(t)
            {
                self.zlyhaj(Porucha::Zdroj(e));
            }
        }
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        match self.krok_zvuku(t) {
            Ok(()) => {}
            Err(PoruchaZvuku::Vystup(e)) => {
                // výstup zmizol: otvoriť, čo je teraz predvolené; keď ani to nejde, obraz pokračuje bez zvuku
                let nedavno = self.znova_ns.is_some_and(|z| t - z < 1_000 * MS);
                self.znova_ns = Some(t);
                let ma_obraz = self.beh.as_ref().is_some_and(|b| b.dekoder.is_some());
                if nedavno && !ma_obraz {
                    self.zlyhaj(Porucha::Trvala(e.to_string()));
                } else {
                    self.znova(t, !nedavno);
                }
            }
            Err(PoruchaZvuku::Subor(e)) => self.zlyhaj(Porucha::Zdroj(e)),
            Err(PoruchaZvuku::Prazdna) => self.znova(t, false),
        }
        let poloha = self.poloha_ns(t);
        if let Some(b) = &mut self.beh {
            b.krok_titulkov(poloha - self.posun_titulkov_ns);
        }
        self.over_usek(t);
        self.uzavri(t);
        self.over_spojenie(t);
        if self.beh.is_none() {
            return self.krok_bez_diela(t);
        }
        self.cakanie(t)
    }

    fn znova(&mut self, t: i64, so_zvukom: bool) {
        let poloha = self.poloha_ns(t);
        self.krok = Krok::default();
        self.zdrzania.rozbeh(t);
        if let Err(e) = self.postav(poloha, so_zvukom) {
            self.zlyhaj(e);
        }
    }

    fn krok_zvuku(&mut self, t: i64) -> Result<(), PoruchaZvuku> {
        let pauza = self.pauza;
        let Some(b) = self.beh.as_mut().filter(|b| !pauza && !b.zvuk_dohral) else { return Ok(()) };
        // prúd drží krok: po ňom ním už môže hrať ďalšia skladba
        let Some(mut prud) = b.prud.take() else { return Ok(()) };
        let vysledok = self.krok_prudu(&mut *prud, t);
        if let Some(b) = self.beh.as_mut().filter(|b| b.prud.is_none()) {
            b.prud = Some(prud);
        }
        vysledok
    }

    fn krok_prudu(&mut self, prud: &mut dyn Prud, t: i64) -> Result<(), PoruchaZvuku> {
        let Some(b) = &mut self.beh else { return Ok(()) };
        if t >= b.dopln_o {
            let mut plny = b.dopln(prud, &mut self.zdrzania)?;
            if !plny && b.p.stav(t).koniec_zvuku {
                plny = self.za_koncom(prud)?;
            }
            let Some(b) = &mut self.beh else { return Ok(()) };
            if !b.znie && b.zapisanych > 0 {
                // s malou zásobou by zvuk hneď stíchol; dlho sa však nečaká, stopa môže byť riedka
                let zasoba = b.zapisanych * 1_000 / u64::from(b.frekvencia) >= ZASOBA_NA_ZACIATOK_MS;
                let dlho = t - *b.prve_ramce_ns.get_or_insert(t) >= NAJDLHSI_ROZBEH_NS;
                b.znie = plny || zasoba || dlho || b.p.stav(t).koniec_zvuku;
                if b.znie {
                    self.zdrzania.meraj(Usek::Zvuk, || prud.rozbehni())?;
                }
            }
            if plny {
                // ďalej, až keď sa minie polovica zásobníka
                b.dopln_o = t + prud.cakanie()?.as_nanos().min(1_000_000_000) as i64;
                if b.dekoder.is_none() {
                    self.zdrzania.ukazana(t, b.p.stav(t).skokov_hodin);
                }
            }
        }
        let Some(b) = &mut self.beh else { return Ok(()) };
        let stav = b.p.stav(t);
        let prerusil_sa = prud.podteceni();
        if prerusil_sa > b.prerusil_sa {
            let kolko = prerusil_sa - std::mem::replace(&mut b.prerusil_sa, prerusil_sa);
            self.pocty.podteceni += kolko;
            let cas = stav.cas_ns.unwrap_or(b.ciel_ns) - b.p.info().zaciatok_ns.unwrap_or(0);
            let dovod = stav.caka_na_udaje.then_some(Dovod::Siet);
            self.zdrzania.prerusenie(kolko, dovod, (t, stav.skokov_hodin), cas);
        }
        let koniec = stav.koniec_zvuku && b.blok.is_none();
        if t < b.merat_o && stav.cas_ns.is_some() && !koniec {
            return Ok(());
        }
        b.merat_o = t + MERANIE_NS;
        let m = self.zdrzania.meraj(Usek::Zvuk, || prud.meranie())?;
        let vlastne = nadvazanie::vlastne(m, b.pred_ramcov);
        // kým zariadenie nehrá, jeho čas nič nehovorí
        if (1..vlastne.odovzdanych_ramcov).contains(&vlastne.oneskorenie_ramcov) {
            b.p.meranie_zvuku(vlastne);
        }
        if koniec && self.prejdi_na_dalsiu(&m, t)? {
            return Ok(());
        }
        let Some(b) = &mut self.beh else { return Ok(()) };
        if koniec && m.oneskorenie_ramcov == 0 {
            b.zvuk_dohral = true;
            // stopa bez jediného zvuku by obraz nikdy nerozbehla
            if m.odovzdanych_ramcov == 0 && b.dekoder.is_some() && stav.cas_ns.is_none() {
                return Err(PoruchaZvuku::Prazdna);
            }
        }
        Ok(())
    }

    /// Fáza po kroku.
    fn uzavri(&mut self, t: i64) {
        let Some(b) = &mut self.beh else { return };
        let video_hotove =
            b.dekoder.as_ref().is_none_or(|d| b.koniec_videa && d.dokoncil() && b.snimky.is_empty());
        if video_hotove {
            b.caka_prvu = false;
        }
        if video_hotove && (b.prud.is_none() || b.zvuk_dohral) {
            if let Some(p) = &mut b.prud {
                let _ = p.pauza(true);
            }
            if self.zastav_na.is_some() || self.pauza {
                return self.zastav_na_konci(t);
            }
            self.faza = Faza::Skoncene;
        } else if b.caka_prvu || !self.pauza && b.stoji_bez_udajov(t) {
            self.faza = Faza::Nacitava;
        } else {
            self.faza = if self.pauza { Faza::Pozastavene } else { Faza::Hra };
        }
    }

    fn cakanie(&self, t: i64) -> Cakanie {
        let c = self.cakanie_filmu(t);
        match self.straty.cakanie(t) {
            // bez karty sa nekreslí, len sa skúša, či už je späť
            Some(o) => Cakanie { najviac: Some(c.najviac.map_or(za(o), |n| n.min(za(o)))), obnovy: None },
            None => c,
        }
    }

    fn cakanie_filmu(&self, t: i64) -> Cakanie {
        let Some(b) = self.beh.as_ref().filter(|_| self.faza != Faza::Skoncene) else {
            return Cakanie::default();
        };
        let stav = b.p.stav(t);
        if b.caka_prvu {
            // zobudí dekodér, alebo sieť
            return Cakanie {
                najviac: Some(if stav.caka_na_udaje { CAKANIE_NA_UDAJE } else { Duration::from_millis(250) }),
                obnovy: None,
            };
        }
        if self.pauza {
            return Cakanie { najviac: self.krok.caka().then(|| za(OBNOVA_NS)), obnovy: None };
        }
        let zvuk = b.prud.as_ref().filter(|_| !b.zvuk_dohral).map(|p| {
            if stav.koniec_zvuku && b.blok.is_none() {
                // zariadenie dohráva posledné rámce
                p.meranie().map_or(za(5 * MS), |m| self.cakanie_na_konci(b, &m, t))
            } else if stav.cas_ns.is_none() {
                Duration::from_millis(5)
            } else {
                za(b.dopln_o - t).max(Duration::from_millis(5))
            }
        });
        let udaje = stav.caka_na_udaje.then_some(CAKANIE_NA_UDAJE);
        let obnovy = b.dekoder.is_some().then(|| b.dalsia_obnova(t, self.volby.oneskorenie_obrazu_ns));
        let usek = self.do_konca_useku(t).map(za);
        Cakanie { najviac: [zvuk, udaje, usek].into_iter().flatten().min(), obnovy }
    }

    pub fn pozastav(&mut self, ano: bool, t: i64) {
        if self.faza == Faza::Skoncene {
            // po konci sa pozastaviť nedá a pustiť znamená od začiatku
            if !ano {
                self.posun(0, t);
            }
            return;
        }
        if ano == self.pauza {
            return;
        }
        self.pauza = ano;
        self.zive.pauza(ano, t);
        self.zastav_na = None;
        let krokom = std::mem::take(&mut self.krok).miesto_ns;
        let Some(b) = &mut self.beh else { return };
        if ano {
            b.p.pauza(t);
        } else {
            b.p.pokracuj(t);
            b.merat_o = 0;
            b.obnovene_ns = None;
            self.zdrzania.rozbeh(t);
            if let Some(m) = krokom {
                // hodiny ostali tam, kde sa pozastavilo; obraz aj zvuk majú pokračovať od ukázanej snímky
                let na = m - b.p.info().zaciatok_ns.unwrap_or(0);
                return self.posun_na(na, t);
            }
        }
        // porucha sa ohlási pri najbližšom zápise
        if let Some(p) = &mut b.prud {
            let _ = p.pauza(ano);
        }
        self.pauza_dalsej(ano);
        self.uzavri(t);
    }

    /// Posun na miesto od začiatku diela: prvá ukázaná bude prvá snímka od tohto času.
    pub fn posun(&mut self, na_ns: i64, t: i64) {
        (self.krok, self.zastav_na) = (Krok::default(), None);
        self.posun_na(na_ns, t);
    }

    fn posun_na(&mut self, na_ns: i64, t: i64) {
        if !self.zive.zivo {
            self.zabudni_dalsiu();
        }
        let Some(b) = self.beh.as_mut().filter(|_| !self.zive.zivo) else { return };
        let info = b.p.info();
        if info.trvanie_ns.is_none() && self.povod != Povod::Subor {
            // z adresy ide vysielanie, nie film: nie je kam sa posunúť
            return;
        }
        let na = na_ns.clamp(0, info.trvanie_ns.unwrap_or(i64::MAX).max(0));
        let ciel = info.zaciatok_ns.unwrap_or(0).saturating_add(na);
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        self.zdrzania.rozbeh(t);
        match b.posun(ciel) {
            Ok(()) => {
                if let Some(v) = &mut b.vopred {
                    v.posun(ciel - self.posun_titulkov_ns);
                }
                if let Some(p) = &mut b.prud {
                    let _ = p.pauza(self.pauza);
                }
                self.faza = Faza::Nacitava;
                self.krok(t, None);
            }
            Err(e) => self.zlyhaj(Porucha::Zdroj(e)),
        }
    }

    /// Zisk platí hneď, vyrovnanie a zosilnenie pre zvuk, ktorý sa ešte len dekóduje.
    pub fn nastav_hlasitost(&mut self, h: Hlasitost) {
        self.hlasitost = h;
        self.hlasitost_dalsej(h.zisk);
        if let Some(h) = &self.nadvazanie.hudba {
            h.ovladanie.zosilni(self.hlasitost.zosilnit_db);
        }
        if let Some(b) = &mut self.beh {
            if self.nadvazanie.hudba.is_none() {
                h.uprav(&mut b.p, &self.uprava);
            }
            if let Some(p) = &mut b.prud {
                let _ = p.hlasitost(h.zisk);
            }
        }
    }

    /// Kam ide zvuk; `None` = predvolený výstup. Prejde naň z rovnakého miesta.
    pub fn vyber_vystup(&mut self, id: Option<String>) {
        self.zvukovka.vyber(id);
        self.kontrola_vystupu_o = i64::MIN;
    }

    /// Iná stopa zvuku z rovnakého miesta.
    pub fn vyber_zvuk(&mut self, stopa: usize, t: i64) {
        self.volby.stopa_zvuku = Some(stopa);
        self.vybrat_titulky = true;
        self.znova(t, true);
    }

    /// Iné titulky alebo žiadne.
    pub fn vyber_titulky(&mut self, stopa: Option<usize>, t: i64) {
        self.titulky = stopa;
        self.vybrat_titulky = false;
        self.platno.obrazove_titulky(ObrazoveTitulky::default());
        if let Some(b) = &mut self.beh {
            b.vyber_titulky(stopa);
        }
        self.priprav_vopred(self.poloha_ns(t));
    }

    /// Zvuk o `ns` neskôr (kladné) alebo skôr než v súbore, najviac o dve sekundy. Zmení sa hneď: obraz trochu
    /// preskočí alebo počká, zvuk sa nepreruší.
    pub fn posun_zvuku(&mut self, ns: i64, t: i64) {
        self.dobieha_do = t + 2 * NAJVIAC_POSUN_ZVUKU_NS;
        self.volby.oneskorenie_obrazu_ns = ns.clamp(-NAJVIAC_POSUN_ZVUKU_NS, NAJVIAC_POSUN_ZVUKU_NS);
        if let Some(b) = &mut self.beh {
            b.p.nastav_oneskorenie_obrazu(self.volby.oneskorenie_obrazu_ns);
        }
    }

    /// Titulky o `ns` neskôr (kladné) alebo skôr, najviac o minútu. Skôr sa dajú ukázať len titulky, ktoré sú už
    /// prečítané: zo súboru na disku ľubovoľne, zo siete asi o pol sekundy.
    pub fn posun_titulkov(&mut self, ns: i64, t: i64) {
        self.posun_titulkov_ns = ns.clamp(-NAJVIAC_POSUN_TITULKOV_NS, NAJVIAC_POSUN_TITULKOV_NS);
        self.priprav_vopred(self.poloha_ns(t));
    }

    /// Titulky s posunom sa zo súboru čítajú zvlášť: ich miesto je inde, než kde sa práve číta obraz.
    fn priprav_vopred(&mut self, poloha_ns: i64) {
        let Some(b) = &mut self.beh else { return };
        let Some(x) = &mut b.titulky else {
            b.vopred = None;
            return;
        };
        if self.posun_titulkov_ns == 0 && b.vopred.is_none() || self.povod != Povod::Subor {
            return;
        }
        if b.vopred.as_ref().is_none_or(|v| v.stopa() != x.index) {
            // súbor bez zoznamu titulkov: ostáva to, čo sa prečíta popri obraze
            b.vopred = (self.zdroj)(None).ok().and_then(|k| Vopred::novy(k, x.index));
        }
        if let Some(v) = &mut b.vopred {
            x.posun();
            v.posun(b.p.info().zaciatok_ns.unwrap_or(0) + poloha_ns - self.posun_titulkov_ns);
        }
    }

    pub fn poloha_ns(&self, t: i64) -> i64 {
        let Some(b) = &self.beh else { return 0 };
        let info = b.p.info();
        let trvanie = info.trvanie_ns.unwrap_or(i64::MAX).max(0);
        if self.faza == Faza::Skoncene && info.trvanie_ns.is_some() {
            return trvanie;
        }
        let znie = b.p.stav(t).cas_ns.map(|c| (c - b.za_hodinami_ns()).max(b.ciel_ns.min(c)));
        let cas = self.krok.miesto_ns.or(znie).unwrap_or(b.ciel_ns);
        cas.saturating_sub(info.zaciatok_ns.unwrap_or(0)).clamp(0, trvanie)
    }

    pub fn stav(&self, t: i64) -> Stav {
        let mut s = Stav { faza: self.faza.clone(), pocty: self.pocty, ..Stav::default() };
        s.vynechania = self.zdrzania.zoznam().to_vec();
        s.prerusenia = self.zdrzania.zvuk().to_vec();
        s.da_sa_znova = self.da_sa_znova;
        s.praca = self.zdrzania.praca();
        s.pocty.kreslenie_us = s.praca.kreslenie_ns / 1_000 / self.pocty.zobrazenych.max(1);
        (s.posun_zvuku_ns, s.posun_titulkov_ns) = (self.volby.oneskorenie_obrazu_ns, self.posun_titulkov_ns);
        if let Some(h) = &self.nadvazanie.hudba {
            (s.dielo, s.ton_a) = (h.cislo, h.ovladanie.ton_a(h.cislo));
        }
        s.ziadost_dalsej = self.nadvazanie.ziadost;
        s.pokus = self.zive.zlyhani + 1;
        s.pozadu_ns = self.zive.zivo.then(|| self.zive.pozadu(t));
        if let Some(b) = &self.beh {
            let info = b.p.info();
            s.poloha_ns = self.poloha_ns(t);
            s.trvanie_ns = info.trvanie_ns;
            let snimka = b.ukazana_ns.filter(|_| self.pauza && !b.caka_prvu);
            s.snimka_ns = snimka.map(|n| n - info.zaciatok_ns.unwrap_or(0));
            s.stopy = b.p.stopy().to_vec();
            s.kapitoly = b.kapitoly.clone();
            s.zvuk = info.zvuk.as_ref().map(|z| z.stopa);
            s.video = b.dekoder.as_ref().and(info.video.as_ref()).map(|v| v.stopa);
            if let Some(x) = &b.titulky {
                s.titulky = Some(x.index);
                s.texty = x.najblizsie(s.poloha_ns - self.posun_titulkov_ns);
                for u in &mut s.texty {
                    u.od_ns += self.posun_titulkov_ns;
                    u.do_ns = u.do_ns.saturating_add(self.posun_titulkov_ns);
                }
            }
            s.upozornenie = b.upozornenie.clone();
            s.pocty.skokov_hodin = b.p.stav(t).skokov_hodin;
            let (ns, paketov) = b.dekoder.as_ref().map_or((0, 0), Dekoder::praca);
            s.pocty.dekodovanie_us = ns / 1_000 / paketov.max(1);
            s.obraz = self.platno.obraz().filter(|_| b.dekoder.is_some());
            s.dekoduje_karta = b.dekoder.as_ref().is_some_and(Dekoder::kartou);
            s.karta_zlyhala = b.dekoder.as_ref().and_then(Dekoder::karta_zlyhala);
        }
        s
    }
}

/// Prečo sa nedá pokračovať.
enum Porucha {
    /// Dielo sa nedá otvoriť alebo čítať; pri živej stanici sa to skúsi znova.
    Zdroj(String),
    /// Nový pokus by nepomohol.
    Trvala(String),
}

enum PoruchaZvuku {
    Vystup(ChybaZvuku),
    Subor(String),
    /// stopa zvuku nič neobsahuje
    Prazdna,
}

impl From<ChybaZvuku> for PoruchaZvuku {
    fn from(e: ChybaZvuku) -> Self {
        Self::Vystup(e)
    }
}

impl<D: Dekoder> Beh<D> {
    /// Dielo na začiatku, zatiaľ bez výstupu zvuku.
    fn nove(p: Prehravanie, dekoder: Option<D>, upozornenie: Option<String>) -> Self {
        let zaciatok = p.info().zaciatok_ns.unwrap_or(0);
        let frekvencia = p.info().zvuk.as_ref().map_or(48_000, |z| z.nastavenie.frekvencia.max(1));
        Self {
            p,
            caka_prvu: dekoder.is_some(),
            dekoder,
            snimky: HashMap::new(),
            casy: HashMap::new(),
            poslane_ns: None,
            riedke: false,
            ponahla: true,
            ukazana_ns: None,
            ukazana_o: None,
            obnovene_ns: None,
            pred_vyberom_ns: None,
            perioda_ns: OBNOVA_NS,
            meska_od: None,
            trvanie_snimky: None,
            druhe_pole_ns: None,
            po_kluc: false,
            koniec_videa: false,
            prud: None,
            frekvencia,
            blok: None,
            zapis_od: 0,
            pred_ramcov: 0,
            preskocit: None,
            preskocene: 0,
            vyprazdnene: false,
            zvuk_dohral: false,
            zapisanych: 0,
            prve_ramce_ns: None,
            znie: false,
            prerusil_sa: 0,
            dopln_o: 0,
            merat_o: 0,
            ciel_ns: zaciatok,
            titulky: None,
            vopred: None,
            chyb: 0,
            upozornenie,
            kapitoly: Arc::default(),
        }
    }

    /// Zo siete nič neprichádza a obraz už stojí.
    fn stoji_bez_udajov(&self, t: i64) -> bool {
        self.ukazana_o.is_some_and(|o| t - o > STOJACI_OBRAZ_NS) && self.p.stav(t).caka_na_udaje
    }

    fn vyber_titulky(&mut self, stopa: Option<usize>) {
        self.titulky = stopa.and_then(|i| StopaTitulkov::nova(i, self.p.stopy().get(i)?));
        self.p.vyber_titulky(self.titulky.as_ref().map(|t| t.index));
    }

    fn krok_titulkov(&mut self, poloha_ns: i64) {
        let zaciatok = self.p.info().zaciatok_ns.unwrap_or(0);
        if let Some(t) = &mut self.titulky {
            let popri = self.p.pakety_titulkov();
            let pakety = match &mut self.vopred {
                Some(v) => v.pakety(zaciatok + poloha_ns),
                None => popri,
            };
            if !pakety.is_empty() && t.pridaj(pakety, zaciatok) {
                t.uprac(poloha_ns);
            }
        }
    }

    /// Posun na čas `ciel` časovej osi média.
    fn posun(&mut self, ciel: i64) -> Result<(), String> {
        self.p.posun(ciel, Posun::Presny).map_err(|e| e.to_string())?;
        self.snimky.clear();
        self.casy.clear();
        self.poslane_ns = None;
        self.riedke = false;
        (self.ukazana_ns, self.ukazana_o) = (None, None);
        self.obnovene_ns = None;
        self.meska_od = None;
        self.druhe_pole_ns = None;
        self.po_kluc = false;
        self.koniec_videa = false;
        self.blok = None;
        (self.zapis_od, self.pred_ramcov) = (0, 0);
        (self.preskocit, self.vyprazdnene) = (None, false);
        self.zvuk_dohral = false;
        (self.zapisanych, self.prve_ramce_ns, self.znie) = (0, None, false);
        self.dopln_o = 0;
        self.merat_o = 0;
        self.ciel_ns = ciel;
        self.chyb = 0;
        if let Some(t) = &mut self.titulky {
            t.posun();
        }
        if let Some(d) = &mut self.dekoder {
            d.posun();
            d.ponahla(true);
            self.caka_prvu = true;
            self.ponahla = true;
        }
        if let Some(p) = &mut self.prud {
            p.zahod().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod skusky;
