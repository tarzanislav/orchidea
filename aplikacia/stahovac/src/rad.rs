//! **Rad sťahovaní** (H469, H476) – vlákno na pozadí, ktoré rozdeľuje sťahovania medzi účty: film, diel, celá séria
//! diel po dieli, relácia z archívu. Okno pridáva úlohy, pozastavuje, pokračuje, ruší a číta snímku radu
//! ([`Rad::snimka`]) na obrazovku Sťahovanie.
//!
//! - **H476 – účty na sťahovanie** ([`crate::ucty_stahovania`]): bez nich sa sťahuje účtom na pozeranie, **po
//!   jednom**. S nimi sa položka sťahuje **prvým účtom zo zoznamu, na ktorom sa nájde** (rovnaký server – čísla
//!   priamo, iný server – prevod [`crate::prevod`]); keď sa nenájde alebo účet vráti chybu obsahu (404, 403 …), skúsi
//!   sa ďalší účet. **Každý účet najviac jedno spojenie naraz** – súbežne beží najviac toľko sťahovaní, koľko je
//!   účtov (strop v nastaveniach), každé iným účtom. Rovnako sa rozdeľuje sonda stôp z Návrhu.
//! - **Pozastaviť** zastaví sťahovanie (stav pokračovania ostane vedľa súboru) a pustí na rad ďalšiu úlohu;
//!   **Pokračovať** ju vráti na začiatok radu – `lyra_stiahnutie::stiahni` nadviaže, kde prestalo.
//! - **Prehrávač má prednosť** ([`Rad::vyhrad`]): kým sa z účtu prehráva, rad ním nesťahuje; prerušené sťahovanie sa
//!   vráti medzi čakajúce a po skončení prehrávania pokračuje samo.
//! - Každá úloha je medzi rozpracovanými ([`crate::rozpracovane`] – bez adries a hesiel, s číslom účtu a odtlačkom),
//!   kým nie je hotová alebo zrušená; po novom spustení sa ukážu ako pozastavené a pokračujú **tým istým účtom**.
//!   Keď ten účet už nie je, ponúkne sa začať znova ([`TEXT_INY_UCET`]).
//! - **Chladné:** vlákno spí na `Condvar`, kým nemá úlohu; pokrok zobudí okno najviac 2× za sekundu.
//! - Riadok denníka po každom behu je len štruktúra (`dennik` – bez názvu a adresy).
//! - **H480 – knižnica:** pred sťahovaním sa titul doplní z rozpracovaného záznamu (Večernica) a s tokenom TMDB
//!   o pôvodný a anglický názov ([`crate::tmdb`] – jedno volanie na titul, výsledok v pamäti aplikácie); hotový
//!   súbor sa potom presunie do `MOVIES`, `TVSHOWS` alebo `TV archív` pod priečinkom sťahovania a dostane meno
//!   podľa názvoslovia z Nastavení ([`lyra_stiahnutie::uloz_do_kniznice`]). Rozpracované `.cast` a stav
//!   pokračovania ostávajú pod dočasným menom plánu (rovnaký kontrolný súčet).

use crate::prevod::{self, Neuspech};
use crate::rozpracovane::{self, OznacenieUctu, Rozpracovane, Zdroj};
use crate::siet::SietOrchidea;
use crate::ucet::Ucet;
use lyra_stiahnutie::kniznica::bez_znaciek_poskytovatela;
use lyra_stiahnutie::{
    ChybaStiahnutia, DruhChyby, Hotove, Nazvoslovie, PlanStiahnutia, SondaStop, StavStopy, TitulKniznice,
    Udalost, VolbyKapitol, VolbyKniznice, VolbyPrebalenia, VolbyStahovania, VyberStop, uloz_do_kniznice,
};
use orchidea_media::DruhStopy;
use orchidea_tv::tvprogram::RiadokStopy;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Najkratší odstup zobudení okna pri pokroku (2× za sekundu).
pub const ODSTUP_POKROKU: Duration = Duration::from_millis(500);

/// H476: rozpracované účtom, ktorý už nie je – ponuka začať znova.
pub const TEXT_INY_UCET: &str = "Rozpracované účtom, ktorý už nie je medzi účtami na sťahovanie – Pokračovať \
     začne sťahovanie znova od začiatku.";

/// H476: položka sa nenašla na žiadnom účte na sťahovanie.
pub const TEXT_NENASLO: &str = "Na účtoch na sťahovanie sa nenašla.";

/// Funkcia, ktorá stiahne plán (skutočná ide cez [`SietOrchidea`]; skúšky môžu dať vlastnú). H476: volá sa súbežne
/// z viacerých vlákien (každé sťahovanie iným účtom).
pub type Stahovac = Box<
    dyn Fn(
            &PlanStiahnutia,
            &Path,
            &VolbyStahovania,
            &AtomicBool,
            &mut dyn FnMut(&Udalost),
        ) -> Result<Hotove, ChybaStiahnutia>
        + Send
        + Sync,
>;

/// Sťahovač cez sieť aplikácie (každé sťahovanie vlastná sieť – jedno spojenie naraz).
pub fn stahovac_siete() -> Stahovac {
    Box::new(|plan, priecinok, volby, zrus, udalost| {
        let mut siet = SietOrchidea::nova();
        let pauza = AtomicBool::new(false);
        lyra_stiahnutie::stiahni(&mut siet, plan, priecinok, volby, zrus, &pauza, udalost)
    })
}

/// Sonda stôp cez sieť aplikácie (H473, H476: v rade – účtom, ktorý je práve voľný).
fn sonda_siete(plan: &PlanStiahnutia) -> Result<SondaStop, String> {
    crate::sonda::sonda_planu(&mut SietOrchidea::nova(), plan)
}

/// Stav úlohy.
#[derive(Debug, Clone, PartialEq)]
pub enum StavUlohy {
    Caka,
    Bezi,
    Pozastavena,
    Hotova,
    /// chyba (text pre človeka)
    Chyba(String),
}

/// Pokrok bežiacej úlohy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pokrok {
    pub bajtov: u64,
    pub celkom: Option<u64>,
    pub segment: u64,
    pub segmentov: Option<u64>,
    pub rychlost_bps: u64,
}

impl Pokrok {
    /// Podiel 0–1 (veľkosť, inak segmenty HLS).
    pub fn podiel(&self) -> Option<f32> {
        match (self.celkom, self.segmentov) {
            (Some(c), _) if c > 0 => Some((self.bajtov.min(c) as f64 / c as f64) as f32),
            (_, Some(n)) if n > 0 => Some((self.segment.min(n) as f64 / n as f64) as f32),
            _ => None,
        }
    }
}

/// Hotový súbor: cesta, dĺžka a jazyky zapísaných stôp.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HotovySubor {
    pub subor: PathBuf,
    pub trvanie_s: u64,
    pub zvuk: Vec<String>,
    pub titulky: Vec<String>,
    /// stopy, ktoré sa nedali zapísať (počet)
    pub preskocenych: usize,
    /// titul, ako sa uložil do knižnice (aj s číslom a názvom z TMDB)
    pub titul: TitulKniznice,
}

/// **H473:** voľby jednej úlohy – výber stôp z návrhu k stiahnutiu a kapitoly. **H479:** diely seriálov dostanú
/// automatické kapitoly od 20 minút (UNIVERSUM ich dielom predvolene nedáva, vlastník ich chce kvôli pretáčaniu).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolbyUlohy {
    pub vyber: VyberStop,
    /// stopy sa pred pridaním nezistili: zistia sa na začiatku sťahovania a vyberú podľa pravidiel
    pub predvyber: Option<crate::vynechane::Predvyber>,
    /// `Some(false)` = bez automatických kapitol, `None` = podľa nastavení
    pub kapitoly: Option<bool>,
    /// H479: automatické kapitoly len pre záznam aspoň takto dlhý (minúty)
    pub kapitoly_od_min: Option<u32>,
}

/// Úloha v rade.
#[derive(Debug, Clone)]
pub struct Uloha {
    pub id: u64,
    pub nazov: String,
    pub plan: PlanStiahnutia,
    pub zaznam: Rozpracovane,
    pub stav: StavUlohy,
    pub pokrok: Pokrok,
    pub hotovy: Option<HotovySubor>,
    /// H473: výber stôp a kapitoly
    pub volby: VolbyUlohy,
    /// H476: meno účtu na sťahovanie, ktorým sa sťahuje (pri účte na pozeranie `None`)
    pub ucet: Option<String>,
    /// H476: čísla účtov, na ktorých sa položka v tomto behu nenašla alebo zlyhala, a posledný dôvod
    pub skusane: Vec<u32>,
    pub dovod: Option<String>,
    /// stopy, ktoré sa sťahujú (z prijatých údajov, bez ďalšieho spojenia); prázdne = ešte sa nevie
    pub stopy: Vec<RiadokStopy>,
}

impl Uloha {
    /// Stály kľúč (rovnaký ako plán a rozpracované).
    pub fn kluc(&self) -> &str {
        &self.plan.kluc
    }

    /// Cesta k výslednému súboru.
    pub fn subor(&self) -> PathBuf {
        match &self.hotovy {
            Some(h) => h.subor.clone(),
            None => self.zaznam.priecinok.join(&self.plan.meno_suboru),
        }
    }
}

/// **H476:** účet, ktorým rad sťahuje: číslo 0 = účet na pozeranie (keď nie sú účty na sťahovanie), inak číslo
/// účtu na sťahovanie; meno od vlastníka („Účet B“).
#[derive(Debug, Clone)]
pub struct UcetRadu {
    pub id: u32,
    pub meno: String,
    pub ucet: Ucet,
}

impl UcetRadu {
    pub fn oznacenie(&self) -> OznacenieUctu {
        OznacenieUctu { id: self.id, odtlacok: self.ucet.odtlacok() }
    }
}

/// Sonda stôp čakajúca na voľný účet.
struct SondaRadu {
    kluc: String,
    zaznam: Rozpracovane,
    plan: PlanStiahnutia,
    skusane: Vec<u32>,
    bezi: bool,
    dovod: Option<String>,
}

/// Čo bude s úlohou, keď sa zastaví.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Po {
    Pozastavit,
    Zrusit,
    /// späť medzi čakajúce: účet potrebuje prehrávač
    Vratit,
}

/// Bežiaca úloha: účet, ktorým sťahuje, príznak zastavenia a čo po ňom.
struct Bezi {
    id: u64,
    odtlacok: u64,
    zrus: Arc<AtomicBool>,
    po: Option<Po>,
}

/// Práca pre voľný účet.
enum Praca {
    Stiahni(u64),
    Sonda(String),
}

#[derive(Default)]
struct Spolocne {
    ulohy: Vec<Uloha>,
    dalsie_id: u64,
    bezia: Vec<Bezi>,
    /// čísla účtov, ktoré práve majú spojenie (sťahovanie alebo sonda)
    obsadene: Vec<u32>,
    /// odtlačky účtov, z ktorých sa prehráva, a tie z nich, ktoré majú otvorené spojenie
    vyhradene: Vec<u64>,
    hraju: Vec<u64>,
    volby: VolbyStahovania,
    koniec: bool,
    /// účet na pozeranie (čísla položiek sú z neho) a účty na sťahovanie so stropom súbežných sťahovaní
    prvy: Option<Ucet>,
    ucty: Vec<UcetRadu>,
    strop: u32,
    sondy: Vec<SondaRadu>,
    hotove_sondy: Vec<(String, Result<SondaStop, String>)>,
    /// H480: názvoslovie mena v knižnici a token TMDB (pôvodný a anglický názov)
    nazvoslovie: Nazvoslovie,
    token_tmdb: Option<String>,
}

impl Spolocne {
    /// Účty, ktorými sa sťahuje: účty na sťahovanie, inak účet na pozeranie (číslo 0).
    fn efektivne(&self) -> Vec<UcetRadu> {
        if self.ucty.is_empty() {
            self.prvy.iter().map(|u| UcetRadu { id: 0, meno: String::new(), ucet: u.clone() }).collect()
        } else {
            self.ucty.clone()
        }
    }

    /// Najviac súbežných spojení (každé iným účtom).
    fn najviac(&self) -> usize {
        if self.ucty.is_empty() { 1 } else { (self.strop.max(1) as usize).min(self.ucty.len()) }
    }

    /// Účty, ktorým sa dá zadať práca.
    fn volne(&self, ef: &[UcetRadu]) -> Vec<u32> {
        let volny =
            |u: &&UcetRadu| !self.obsadene.contains(&u.id) && !self.vyhradene.contains(&u.ucet.odtlacok());
        ef.iter().filter(volny).map(|u| u.id).collect()
    }

    /// Má účet otvorené spojenie (sťahovanie, sonda alebo prehrávač)?
    fn pouziva_sa(&self, odtlacok: u64) -> bool {
        self.hraju.contains(&odtlacok)
            || self.bezia.iter().any(|b| b.odtlacok == odtlacok)
            || self.efektivne().iter().any(|u| u.ucet.odtlacok() == odtlacok && self.obsadene.contains(&u.id))
    }

    /// Rozpracované s účtom, ktorý už nie je → ponuka začať znova (bez označenia účtu). `true` = zmena.
    fn over_oznacenia(&mut self) -> bool {
        let ef = self.efektivne();
        if ef.is_empty() {
            return false;
        }
        let mut zmena = false;
        for u in &mut self.ulohy {
            if matches!(u.stav, StavUlohy::Bezi | StavUlohy::Hotova) {
                continue;
            }
            let Some(o) = u.zaznam.ucet else { continue };
            match ef.iter().find(|x| x.oznacenie() == o) {
                Some(x) => u.ucet = (x.id > 0).then(|| x.meno.clone()),
                None => {
                    u.zaznam.ucet = None;
                    u.ucet = None;
                    u.stav = StavUlohy::Chyba(TEXT_INY_UCET.into());
                    zmena = true;
                }
            }
        }
        zmena
    }

    /// Ďalšia práca a voľný účet; druhá hodnota = zmenil sa stav úloh (zobudiť okno).
    fn vyber(&mut self) -> (Option<(Praca, UcetRadu)>, bool) {
        let ef = self.efektivne();
        if ef.is_empty() || self.koniec {
            return (None, false);
        }
        let plne = self.obsadene.len() >= self.najviac();
        let volne = self.volne(&ef);
        let mut zmena = false;
        // sondy stôp majú prednosť (krátke)
        let mut i = 0;
        while i < self.sondy.len() {
            if self.sondy[i].bezi {
                i += 1;
                continue;
            }
            let kand: Vec<&UcetRadu> = ef.iter().filter(|u| !self.sondy[i].skusane.contains(&u.id)).collect();
            if kand.is_empty() {
                let s = self.sondy.remove(i);
                self.hotove_sondy.push((s.kluc, Err(s.dovod.unwrap_or_else(|| TEXT_NENASLO.into()))));
                zmena = true;
                continue;
            }
            if !plne && let Some(u) = kand.into_iter().find(|u| volne.contains(&u.id)) {
                self.sondy[i].bezi = true;
                self.obsadene.push(u.id);
                return (Some((Praca::Sonda(self.sondy[i].kluc.clone()), u.clone())), true);
            }
            i += 1;
        }
        for i in 0..self.ulohy.len() {
            if self.ulohy[i].stav != StavUlohy::Caka {
                continue;
            }
            let u = &mut self.ulohy[i];
            let ucet = match u.zaznam.ucet {
                // rozpracované pokračuje tým istým účtom
                Some(o) => match ef.iter().find(|x| x.oznacenie() == o) {
                    Some(x) => Some(x),
                    None => {
                        u.zaznam.ucet = None;
                        u.stav = StavUlohy::Chyba(TEXT_INY_UCET.into());
                        zmena = true;
                        continue;
                    }
                },
                None => {
                    let kand: Vec<&UcetRadu> = ef.iter().filter(|x| !u.skusane.contains(&x.id)).collect();
                    if kand.is_empty() {
                        let d = u.dovod.take().unwrap_or_else(|| TEXT_NENASLO.into());
                        u.stav = StavUlohy::Chyba(format!("{d} Pokračovať skúsi znova."));
                        u.skusane.clear();
                        zmena = true;
                        continue;
                    }
                    kand.into_iter().find(|x| volne.contains(&x.id))
                }
            };
            if let Some(x) = ucet.filter(|x| !plne && volne.contains(&x.id)) {
                u.stav = StavUlohy::Bezi;
                u.pokrok = Pokrok::default();
                u.ucet = (x.id > 0).then(|| x.meno.clone());
                self.obsadene.push(x.id);
                return (Some((Praca::Stiahni(u.id), x.clone())), true);
            }
        }
        (None, zmena)
    }
}

/// Čo potrebujú vlákna sťahovania (nemenné).
struct Kontext {
    app: PathBuf,
    pamat: PathBuf,
    hodiny: fn() -> i64,
    pasmo_min: i32,
    zobud: crate::pracovnik::Zobud,
    stahovac: Stahovac,
    sondovac: fn(&PlanStiahnutia) -> Result<SondaStop, String>,
}

type Zdielane = Arc<(Mutex<Spolocne>, Condvar)>;

fn zamkni(s: &Zdielane) -> std::sync::MutexGuard<'_, Spolocne> {
    s.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Rad sťahovaní.
pub struct Rad {
    spolocne: Zdielane,
    priecinok_aplikacie: PathBuf,
}

impl std::fmt::Debug for Rad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rad")
    }
}

fn hotovy_subor(h: &Hotove, titul: TitulKniznice) -> HotovySubor {
    let jazyky = |d: DruhStopy| -> Vec<String> {
        h.stopy
            .iter()
            .filter(|s| s.druh == d && matches!(s.stav, StavStopy::Zapisana { .. }))
            .map(|s| s.jazyk.clone().unwrap_or_else(|| "?".into()))
            .collect()
    };
    HotovySubor {
        subor: h.subor.clone(),
        trvanie_s: (h.trvanie_ms.max(0) / 1000) as u64,
        zvuk: jazyky(DruhStopy::Zvuk),
        titulky: jazyky(DruhStopy::Titulky),
        preskocenych: h.stopy.iter().filter(|s| matches!(s.stav, StavStopy::Preskocena(_))).count(),
        titul,
    }
}

/// Plán položky pre účet: účet na pozeranie – plán z neho, inak prevod na účet na sťahovanie.
fn plan_pre_ucet(
    k: &Kontext,
    prvy: Option<&Ucet>,
    zaznam: &Rozpracovane,
    plan: &PlanStiahnutia,
    ucet: &UcetRadu,
) -> Result<PlanStiahnutia, Neuspech> {
    if ucet.id == 0 {
        return Ok(plan.clone());
    }
    // katalóg trvalých označení staníc (len archív, z pamäte – bez siete)
    let katalog_stanic = matches!(zaznam.zdroj, Zdroj::Archiv { .. })
        .then(|| std::fs::read_to_string(k.pamat.join(crate::katalog_stanic::SUBOR_KATALOGU)).ok())
        .flatten()
        .and_then(|t| orchidea_tvprogram::KatalogStanic::citaj(&t).ok());
    prevod::plan_na_ucte(
        zaznam,
        prvy.map(|u| u.server.as_str()),
        &ucet.ucet,
        &k.pamat,
        k.hodiny,
        katalog_stanic.as_ref(),
    )
}

/// Záznam a plán archívu s iným posunom času servera (`None` = nie je to archív alebo sa nič nemení).
fn s_posunom(u: &Uloha, prvy: &Ucet, minut: i32) -> Option<(Rozpracovane, PlanStiahnutia)> {
    let mut z = u.zaznam.clone();
    match &mut z.zdroj {
        Zdroj::Archiv { posun_servera_min, .. } if *posun_servera_min != minut => *posun_servera_min = minut,
        _ => return None,
    }
    let plan = z.plan(&prvy.prihlasenie()).ok()?;
    Some((z, plan))
}

/// Plán po zistení, že server začal archív o `rozdiel_s` inde, a opravený posun (minúty).
fn opraveny_plan(
    k: &Kontext,
    u: &Uloha,
    prvy: Option<&Ucet>,
    ucet: &UcetRadu,
    rozdiel_s: i64,
) -> Option<(PlanStiahnutia, i32)> {
    let Zdroj::Archiv { posun_servera_min, .. } = u.zaznam.zdroj else { return None };
    let minut = crate::cas_servera::opraveny(posun_servera_min, rozdiel_s)?;
    let (z, p) = s_posunom(u, prvy.unwrap_or(&ucet.ucet), minut)?;
    Some((plan_pre_ucet(k, prvy, &z, &p, ucet).ok()?, minut))
}

/// **H480:** titul pred sťahovaním – údaje zo záznamu (Večernica: druh, pôvodný názov, rok, TMDB), s tokenom názvy
/// z TMDB; mená do MKV (`Title`, značky) bez predpôn poskytovateľa a s pôvodným názvom (`ORIGINAL/TITLE`).
fn priprav_titul(pamat: &Path, plan: &mut PlanStiahnutia, zaznam: &Rozpracovane, token: Option<&str>) {
    if let Some(t) = &zaznam.titul {
        plan.kniznica.prevezmi(t);
    }
    // relácia z programu „Lipka a Javor IV (12)“ – priečinok a hľadanie len podľa mena seriálu
    if plan.kniznica.z_archivu && plan.kniznica.serial() {
        plan.kniznica.nazov = orchidea_tvprogram::rozpoznanie::rozdel_nazov(&plan.kniznica.nazov).0;
    }
    if let Some(token) = token
        && let Some(n) = crate::tmdb::zisti(&plan.kniznica, token, pamat, &mut crate::tmdb::prenos_siete)
    {
        crate::tmdb::dopln(&mut plan.kniznica, &n);
    }
    plan.nazov = bez_znaciek_poskytovatela(&plan.nazov);
    for n in [&mut plan.znacky.nazov, &mut plan.znacky.serial].into_iter().flatten() {
        *n = bez_znaciek_poskytovatela(n);
    }
    if plan.znacky.povodny_nazov.is_none() {
        plan.znacky.povodny_nazov.clone_from(&plan.kniznica.povodny);
    }
    // archív rozpoznaný ako diel seriálu: značky seriálu (úroveň 70 a 60) ako pri VOD
    if let lyra_stiahnutie::DruhTitulu::Diel { seria, diel } = plan.kniznica.druh
        && plan.znacky.serial.is_none()
    {
        plan.znacky.serial = Some(bez_znaciek_poskytovatela(&plan.kniznica.nazov));
        (plan.znacky.seria, plan.znacky.diel) = (Some(seria), diel);
    }
    if plan.znacky.tmdb.is_none() {
        let druh = if plan.kniznica.serial() { "tv" } else { "movie" };
        plan.znacky.tmdb = plan.kniznica.tmdb.map(|t| format!("{druh}/{t}"));
    }
}

/// **H480:** hotový súbor do knižnice pod priečinkom sťahovania; chyba = súbor ostane, kde je (upozornenie).
fn do_kniznice(
    h: &mut Hotove,
    plan: &PlanStiahnutia,
    koren: &Path,
    volby: &VolbyStahovania,
    nazvoslovie: Nazvoslovie,
) -> Option<String> {
    let v = VolbyKniznice {
        nazvoslovie,
        preferovane: volby.prebalenie.preferovane_jazyky.clone(),
        ..VolbyKniznice::default()
    };
    match uloz_do_kniznice(&h.subor, koren, &plan.kniznica, &v) {
        Ok(c) => {
            h.subor = c;
            None
        }
        Err(e) => {
            Some(format!("Súbor sa nepodarilo presunúť do knižnice ({e}) – ostal v priečinku sťahovania."))
        }
    }
}

/// Archív dal citeľne menej, než má relácia (server viac neposlal) – upozornenie s minútami.
fn kratsi_zaznam(trvanie_ms: i64, plan: &PlanStiahnutia) -> Option<String> {
    let o = plan.orezanie?;
    let (mam, cakane) = (trvanie_ms as f64 / 60_000.0, (o.koniec_s - o.zaciatok_s) / 60.0);
    (mam < 0.9 * cakane).then(|| {
        format!("Záznam má {} z {} minút – viac server z archívu neposlal.", mam.round(), cakane.round())
    })
}

/// Výsledok behu úlohy.
enum Beh {
    Nenaslo(Neuspech),
    Zastavene,
    Priecinok(String),
    Stiahnutie(Result<Hotove, ChybaStiahnutia>),
}

/// Vlákno jedného sťahovania účtom `ucet`.
fn stiahni_ulohu(s: &Zdielane, k: &Kontext, id: u64, ucet: UcetRadu) {
    let zrus = Arc::new(AtomicBool::new(false));
    let mut upozornenie: Option<String> = None;
    let (uloha, volby, prvy, nazvoslovie, token) = {
        let mut q = zamkni(s);
        let Some(u) = q.ulohy.iter().find(|u| u.id == id).cloned() else {
            q.obsadene.retain(|&x| x != ucet.id);
            s.1.notify_all();
            return;
        };
        let mut v = q.volby.clone();
        // Čas v programe staníc býva nepresný. Minúty navyše preto v súbore ostanú (na začiatku relácie a za jej koncom
        // je kapitola); keby sa odrezali podľa programu, chýbal by koniec relácie, ktorá sa predĺžila.
        v.orezat = false;
        // H473: výber stôp a kapitoly úlohy
        v.prebalenie.vyber = u.volby.vyber.clone();
        if let Some(kap) = u.volby.kapitoly {
            v.prebalenie.kapitoly.automaticke &= kap;
        }
        if let Some(m) = u.volby.kapitoly_od_min {
            v.prebalenie.kapitoly.od_dlzky_min = m;
        }
        let odtlacok = ucet.ucet.odtlacok();
        // účet si medzitým vyhradil prehrávač
        let po = q.vyhradene.contains(&odtlacok).then_some(Po::Vratit);
        zrus.store(po.is_some(), Ordering::SeqCst);
        q.bezia.push(Bezi { id, odtlacok, zrus: zrus.clone(), po });
        let prvy = q.prvy.clone();
        (u, v, prvy, q.nazvoslovie, q.token_tmdb.clone())
    };
    (k.zobud)();
    // archív: známy posun času servera tohto účtu (zistený pri predošlom sťahovaní)
    let mut uloha = uloha;
    let znamy = crate::cas_servera::nacitaj(&k.app, ucet.ucet.odtlacok());
    if let Some((z, p)) = znamy.and_then(|m| s_posunom(&uloha, prvy.as_ref().unwrap_or(&ucet.ucet), m)) {
        (uloha.zaznam, uloha.plan) = (z, p);
    }
    let mut titul = TitulKniznice::default();
    let beh = match plan_pre_ucet(k, prvy.as_ref(), &uloha.zaznam, &uloha.plan, &ucet) {
        Err(n) => Beh::Nenaslo(n),
        Ok(_) if zrus.load(Ordering::SeqCst) => Beh::Zastavene,
        Ok(mut plan) => {
            priprav_titul(&k.pamat, &mut plan, &uloha.zaznam, token.as_deref());
            // účet sa zapamätá medzi rozpracovanými (pokračovanie tým istým účtom)
            {
                let mut q = zamkni(s);
                if let Some(u) = q.ulohy.iter_mut().find(|u| u.id == id) {
                    u.zaznam.ucet = Some(ucet.oznacenie());
                    let _ = rozpracovane::pridaj(&k.app, &u.zaznam);
                }
            }
            let priecinok = uloha.zaznam.priecinok.clone();
            match std::fs::create_dir_all(&priecinok) {
                Err(e) => {
                    Beh::Priecinok(format!("Priečinok sa nedá vytvoriť ({e}). Zmeň ho v Nastaveniach."))
                }
                Ok(()) => {
                    let mut posledne = Instant::now() - ODSTUP_POKROKU;
                    let mut pokrok = |u: &Udalost| {
                        if let Udalost::Stopy(v) = u {
                            if let Some(x) = zamkni(s).ulohy.iter_mut().find(|x| x.id == id) {
                                x.stopy = v.iter().map(crate::sonda::riadok_stopy).collect();
                            }
                            (k.zobud)();
                            return;
                        }
                        let Udalost::Pokrok { bajtov, celkom, segment, segmentov, rychlost_bps } = *u else {
                            return;
                        };
                        let p = Pokrok { bajtov, celkom, segment, segmentov, rychlost_bps };
                        if let Some(x) = zamkni(s).ulohy.iter_mut().find(|x| x.id == id) {
                            x.pokrok = p;
                        }
                        if posledne.elapsed() >= ODSTUP_POKROKU {
                            posledne = Instant::now();
                            (k.zobud)();
                        }
                    };
                    let mut volby = volby;
                    volby.over_cas_servera = matches!(uloha.zaznam.zdroj, Zdroj::Archiv { .. });
                    // neúspešná sonda sťahovanie nezastaví, vtedy sa stiahne všetko
                    if let Some(p) = &uloha.volby.predvyber
                        && let Ok(s) = (k.sondovac)(&plan)
                    {
                        volby.prebalenie.vyber = p.vyber(&s);
                    }
                    let mut r = (k.stahovac)(&plan, &priecinok, &volby, &zrus, &mut pokrok);
                    if let Err(e) = &r
                        && e.druh == DruhChyby::CasServera
                    {
                        let _ = crate::dennik::zapis(&k.app, &e.zhrnutie, (k.hodiny)(), k.pasmo_min);
                        let rozdiel_s = e.zhrnutie.posun_pdt.map_or(0, |p| p.0);
                        let oprava = opraveny_plan(k, &uloha, prvy.as_ref(), &ucet, rozdiel_s);
                        if let Some((mut novy, minut)) = oprava {
                            priprav_titul(&k.pamat, &mut novy, &uloha.zaznam, token.as_deref());
                            r = (k.stahovac)(&novy, &priecinok, &volby, &zrus, &mut pokrok);
                            // značka servera po oprave sedí → posun platí pre celý účet
                            if !matches!(&r, Err(e) if e.druh == DruhChyby::CasServera) {
                                let _ = crate::cas_servera::uloz(&k.app, ucet.ucet.odtlacok(), minut);
                                plan = novy;
                            }
                        }
                    }
                    let zhrnutie = match &r {
                        Ok(h) => &h.zhrnutie,
                        Err(e) => &e.zhrnutie,
                    };
                    let _ = crate::dennik::zapis(&k.app, zhrnutie, (k.hodiny)(), k.pasmo_min);
                    if let Ok(h) = &mut r {
                        upozornenie = do_kniznice(h, &plan, &priecinok, &volby, nazvoslovie)
                            .or_else(|| kratsi_zaznam(h.trvanie_ms, &plan));
                        titul.clone_from(&plan.kniznica);
                    }
                    Beh::Stiahnutie(r)
                }
            }
        }
    };
    let mut q = zamkni(s);
    let po = q.bezia.iter().position(|b| b.id == id).and_then(|i| q.bezia.remove(i).po);
    q.obsadene.retain(|&x| x != ucet.id);
    // ďalší účet, na ktorom sa položka ešte neskúšala (prechod pri chybe obsahu)
    let ef = q.efektivne();
    if let Some(i) = q.ulohy.iter().position(|x| x.id == id) {
        let iny = ef.iter().any(|x| x.id != ucet.id && !q.ulohy[i].skusane.contains(&x.id));
        let app = &k.app;
        let kluc = q.ulohy[i].kluc().to_string();
        let zastavena = |q: &mut Spolocne, po: Option<Po>| match po {
            Some(Po::Zrusit) => {
                let _ = rozpracovane::odober(app, &kluc);
                q.ulohy.remove(i);
            }
            Some(Po::Vratit) => q.ulohy[i].stav = StavUlohy::Caka,
            _ => q.ulohy[i].stav = StavUlohy::Pozastavena,
        };
        match beh {
            Beh::Nenaslo(n) => {
                let u = &mut q.ulohy[i];
                u.skusane.push(ucet.id);
                u.dovod = Some(format!("{}: {}.", ucet.meno, n.text()));
                u.zaznam.ucet = None;
                u.ucet = None;
                match po {
                    None => u.stav = StavUlohy::Caka,
                    po => zastavena(&mut q, po),
                }
            }
            Beh::Zastavene => zastavena(&mut q, po),
            Beh::Priecinok(t) => q.ulohy[i].stav = StavUlohy::Chyba(t),
            Beh::Stiahnutie(Ok(h)) => {
                let _ = rozpracovane::odober(app, &kluc);
                q.ulohy[i].stav = StavUlohy::Hotova;
                q.ulohy[i].hotovy = Some(hotovy_subor(&h, titul));
                if upozornenie.is_some() {
                    q.ulohy[i].dovod = upozornenie;
                }
            }
            Beh::Stiahnutie(Err(e)) if e.druh == DruhChyby::Zrusene => zastavena(&mut q, po),
            Beh::Stiahnutie(Err(e)) if e.druh == DruhChyby::Existuje => {
                let _ = rozpracovane::odober(app, &kluc);
                q.ulohy[i].stav = StavUlohy::Chyba(
                    "Súbor s týmto menom už existuje – nič sa nesťahovalo. Presuň ho alebo zmaž a skús znova.".into(),
                );
            }
            Beh::Stiahnutie(Err(e)) if iny && matches!(e.druh, DruhChyby::Nedostupne | DruhChyby::Obsah) => {
                // účet obsah nedal – skúsi sa ďalší účet (od začiatku, iný kontrolný súčet plánu)
                let u = &mut q.ulohy[i];
                u.skusane.push(ucet.id);
                u.dovod = Some(format!("{}: {}", ucet.meno, crate::rozhranie::text_chyby_stiahnutia(&e)));
                u.zaznam.ucet = None;
                u.ucet = None;
                u.stav = StavUlohy::Caka;
            }
            Beh::Stiahnutie(Err(e)) => {
                q.ulohy[i].stav = StavUlohy::Chyba(format!(
                    "{} Stiahnutá časť ostala – Pokračovať skúsi znova.",
                    crate::rozhranie::text_chyby_stiahnutia(&e)
                ))
            }
        }
    }
    drop(q);
    s.1.notify_all();
    (k.zobud)();
}

/// Vlákno sondy stôp účtom `ucet`.
fn sonduj(s: &Zdielane, k: &Kontext, kluc: &str, ucet: UcetRadu) {
    let x = {
        let q = zamkni(s);
        q.sondy.iter().find(|x| x.kluc == kluc).map(|x| (x.zaznam.clone(), x.plan.clone(), q.prvy.clone()))
    };
    let r = match &x {
        Some((zaznam, plan, prvy)) => plan_pre_ucet(k, prvy.as_ref(), zaznam, plan, &ucet)
            .map_err(|n| format!("{}: {}", ucet.meno, n.text()))
            .and_then(|p| (k.sondovac)(&p)),
        None => Err(String::new()),
    };
    let mut q = zamkni(s);
    q.obsadene.retain(|&x| x != ucet.id);
    if let Some(i) = q.sondy.iter().position(|x| x.kluc == kluc) {
        match r {
            Ok(st) => {
                let x = q.sondy.remove(i);
                q.hotove_sondy.push((x.kluc, Ok(st)));
            }
            Err(e) => {
                // ďalší účet (keď už nie je, výber radu vráti poslednú chybu)
                let x = &mut q.sondy[i];
                x.skusane.push(ucet.id);
                x.dovod = Some(e);
                x.bezi = false;
            }
        }
    }
    drop(q);
    s.1.notify_all();
    (k.zobud)();
}

impl Rad {
    /// Spustí vlákno radu. `priecinok_aplikacie` – rozpracované, denník a pamäť; `pasmo_min` – čas v denníku.
    pub fn spusti(
        priecinok_aplikacie: &Path,
        stahovac: Stahovac,
        hodiny: fn() -> i64,
        pasmo_min: i32,
        zobud: crate::pracovnik::Zobud,
    ) -> Rad {
        let spolocne: Zdielane = Arc::default();
        let k = Arc::new(Kontext {
            app: priecinok_aplikacie.to_path_buf(),
            pamat: priecinok_aplikacie.join("pamat"),
            hodiny,
            pasmo_min,
            zobud,
            stahovac,
            sondovac: sonda_siete,
        });
        let s = spolocne.clone();
        std::thread::Builder::new()
            .name("stahovanie".into())
            .spawn(move || {
                loop {
                    let (praca, ucet) = {
                        let mut q = zamkni(&s);
                        loop {
                            if q.koniec {
                                return;
                            }
                            let (p, zmena) = q.vyber();
                            if zmena {
                                (k.zobud)();
                            }
                            if let Some(x) = p {
                                break x;
                            }
                            q = s.1.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let (s2, k2) = (s.clone(), k.clone());
                    let uid = ucet.id;
                    let (id_ulohy, kluc_sondy) = match &praca {
                        Praca::Stiahni(id) => (Some(*id), None),
                        Praca::Sonda(kl) => (None, Some(kl.clone())),
                    };
                    let r =
                        std::thread::Builder::new().name("stahovanie-ucet".into()).spawn(
                            move || match praca {
                                Praca::Stiahni(id) => stiahni_ulohu(&s2, &k2, id, ucet),
                                Praca::Sonda(kluc) => sonduj(&s2, &k2, &kluc, ucet),
                            },
                        );
                    if r.is_err() {
                        // vlákno sa nedalo spustiť – účet sa uvoľní, práca počká
                        let mut q = zamkni(&s);
                        q.obsadene.retain(|&x| x != uid);
                        match id_ulohy {
                            Some(id) => q
                                .ulohy
                                .iter_mut()
                                .filter(|u| u.id == id)
                                .for_each(|u| u.stav = StavUlohy::Caka),
                            None => q
                                .sondy
                                .iter_mut()
                                .filter(|x| Some(&x.kluc) == kluc_sondy.as_ref())
                                .for_each(|x| x.bezi = false),
                        }
                        drop(q);
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            })
            .ok();
        Rad { spolocne, priecinok_aplikacie: priecinok_aplikacie.to_path_buf() }
    }

    fn zamok(&self) -> std::sync::MutexGuard<'_, Spolocne> {
        zamkni(&self.spolocne)
    }

    /// **H476:** účet na pozeranie (čísla položiek sú z neho; bez účtov na sťahovanie sa sťahuje ním), účty na
    /// sťahovanie v poradí a strop súbežných sťahovaní. Rozpracované s účtom, ktorý už nie je, ponúknu začať znova.
    pub fn nastav_ucty(&self, prvy: Option<Ucet>, ucty: Vec<UcetRadu>, strop: u32) {
        let mut q = self.zamok();
        q.prvy = prvy;
        q.ucty = ucty;
        q.strop = strop;
        q.over_oznacenia();
        drop(q);
        self.spolocne.1.notify_all();
    }

    /// Sú zadané účty na sťahovanie?
    pub fn ma_ucty(&self) -> bool {
        !self.zamok().ucty.is_empty()
    }

    /// **H476:** sonda stôp položky návrhu – účtom, ktorý je voľný (prevod ako pri sťahovaní). Výsledok vezme okno
    /// cez [`Rad::vezmi_sondy`].
    pub fn sonda(&self, kluc: String, zaznam: Rozpracovane, plan: PlanStiahnutia) {
        let mut q = self.zamok();
        if q.sondy.iter().any(|x| x.kluc == kluc) {
            return;
        }
        q.sondy.push(SondaRadu { kluc, zaznam, plan, skusane: Vec::new(), bezi: false, dovod: None });
        drop(q);
        self.spolocne.1.notify_all();
    }

    /// Hotové sondy (kľúč položky, výsledok).
    pub fn vezmi_sondy(&self) -> Vec<(String, Result<SondaStop, String>)> {
        std::mem::take(&mut self.zamok().hotove_sondy)
    }

    /// Čaká sonda položky na voľný účet alebo práve beží?
    pub fn caka_sonda(&self, kluc: &str) -> bool {
        self.zamok().sondy.iter().any(|x| x.kluc == kluc)
    }

    /// Podklad na prevod (meno a `epg_channel_id` stanice) úlohám archívu, ktoré ho ešte nemajú (rozpracované
    /// z minula – stanice sa načítajú až po spustení radu).
    pub fn dopln_podklady(&self, podklad: &dyn Fn(u64) -> Option<rozpracovane::Podklad>) {
        for u in &mut self.zamok().ulohy {
            if let Zdroj::Archiv { stream_id, .. } = u.zaznam.zdroj
                && u.zaznam.podklad.stanica.is_none()
                && let Some(p) = podklad(stream_id)
            {
                u.zaznam.podklad = p;
            }
        }
    }

    /// Koľko sťahovaní práve beží (skúšky).
    pub fn bezi(&self) -> usize {
        self.zamok().bezia.len()
    }

    /// Voľby sťahovania (preferované jazyky) pre ďalšie úlohy.
    pub fn nastav_jazyky(&self, jazyky: &[String]) {
        self.nastav_prebalenie(jazyky, true, 5);
    }

    /// **H473:** preferované jazyky dabingu a automatické kapitoly (každých `kazdych_min` minút).
    pub fn nastav_prebalenie(&self, jazyky: &[String], kapitoly: bool, kazdych_min: u32) {
        let mut q = self.zamok();
        q.volby = VolbyStahovania {
            tempo: q.volby.tempo,
            prebalenie: VolbyPrebalenia {
                preferovane_jazyky: jazyky.to_vec(),
                kapitoly: VolbyKapitol {
                    automaticke: kapitoly,
                    kazdych_min: kazdych_min.clamp(1, 240),
                    ..VolbyKapitol::default()
                },
                ..VolbyPrebalenia::default()
            },
            ..VolbyStahovania::default()
        };
    }

    /// Šetrné tempo ďalších úloh (násobok rýchlosti pozerania, 0 = naplno).
    pub fn nastav_tempo(&self, tempo: u32) {
        self.zamok().volby.tempo = (tempo > 0).then_some(tempo);
    }

    /// **H480:** názvoslovie mena v knižnici a token TMDB (pôvodný a anglický názov) pre ďalšie úlohy.
    pub fn nastav_kniznicu(&self, nazvoslovie: Nazvoslovie, token_tmdb: Option<String>) {
        let mut q = self.zamok();
        q.nazvoslovie = nazvoslovie;
        q.token_tmdb = token_tmdb.filter(|t| !t.trim().is_empty());
    }

    /// Skúšky: voľby sťahovania celé (napr. kratšie pauzy).
    pub fn nastav_volby(&self, v: VolbyStahovania) {
        self.zamok().volby = v;
    }

    /// Je úloha s týmto kľúčom v rade (nie chybná)?
    pub fn obsahuje(&self, kluc: &str) -> bool {
        self.zamok().ulohy.iter().any(|u| u.kluc() == kluc && !matches!(u.stav, StavUlohy::Chyba(_)))
    }

    /// Pridá úlohu (na koniec radu); `pozastavena` = rozpracovaná z minula (čaká na Pokračovať). Zapíše ju medzi
    /// rozpracované. `None` = taká úloha už je v rade.
    pub fn pridaj(
        &self,
        nazov: &str,
        plan: PlanStiahnutia,
        zaznam: Rozpracovane,
        pozastavena: bool,
    ) -> Option<u64> {
        self.pridaj_s(nazov, plan, zaznam, pozastavena, VolbyUlohy::default())
    }

    /// **H473:** pridá úlohu s výberom stôp a kapitolami.
    pub fn pridaj_s(
        &self,
        nazov: &str,
        plan: PlanStiahnutia,
        zaznam: Rozpracovane,
        pozastavena: bool,
        volby: VolbyUlohy,
    ) -> Option<u64> {
        let mut zaznam = zaznam;
        // H480: titul do knižnice sa zapamätá medzi rozpracovanými (druh, rok, TMDB aj po novom spustení)
        if zaznam.titul.is_none() {
            zaznam.titul = Some(plan.kniznica.clone());
        }
        let mut q = self.zamok();
        if let Some(i) = q.ulohy.iter().position(|u| u.plan.kluc == plan.kluc) {
            // chybnú úlohu nahradí nová (znova), inak nič
            if !matches!(q.ulohy[i].stav, StavUlohy::Chyba(_)) {
                return None;
            }
            q.ulohy.remove(i);
        }
        if !pozastavena {
            let _ = rozpracovane::pridaj(&self.priecinok_aplikacie, &zaznam);
        }
        q.dalsie_id += 1;
        let id = q.dalsie_id;
        q.ulohy.push(Uloha {
            id,
            nazov: nazov.to_string(),
            plan,
            zaznam,
            stav: if pozastavena { StavUlohy::Pozastavena } else { StavUlohy::Caka },
            pokrok: Pokrok::default(),
            hotovy: None,
            volby,
            ucet: None,
            skusane: Vec::new(),
            dovod: None,
            stopy: Vec::new(),
        });
        // H476: rozpracované s účtom, ktorý už nie je → ponuka začať znova
        q.over_oznacenia();
        drop(q);
        self.spolocne.1.notify_all();
        Some(id)
    }

    /// Pozastaví úlohu (bežiacu zastaví, čakajúcu odloží).
    pub fn pozastav(&self, id: u64) {
        let mut q = self.zamok();
        if let Some(b) = q.bezia.iter_mut().find(|b| b.id == id) {
            b.po = Some(Po::Pozastavit);
            b.zrus.store(true, Ordering::SeqCst);
        } else if let Some(u) = q.ulohy.iter_mut().find(|u| u.id == id && u.stav == StavUlohy::Caka) {
            u.stav = StavUlohy::Pozastavena;
        }
    }

    /// Pokračuje v pozastavenej alebo chybnej úlohe – na začiatok radu.
    pub fn pokracuj(&self, id: u64) {
        let mut q = self.zamok();
        if let Some(i) = q
            .ulohy
            .iter()
            .position(|u| u.id == id && matches!(u.stav, StavUlohy::Pozastavena | StavUlohy::Chyba(_)))
        {
            let mut u = q.ulohy.remove(i);
            u.stav = StavUlohy::Caka;
            // H476: nový pokus na všetkých účtoch; účet, ktorý už nie je, sa zabudne (začne sa znova)
            u.skusane.clear();
            u.dovod = None;
            let ef = q.efektivne();
            if u.zaznam.ucet.is_some_and(|o| !ef.iter().any(|x| x.oznacenie() == o)) {
                u.zaznam.ucet = None;
                u.ucet = None;
            }
            let _ = rozpracovane::pridaj(&self.priecinok_aplikacie, &u.zaznam);
            // pred ostatné čakajúce
            let kam = q.ulohy.iter().position(|x| x.stav == StavUlohy::Caka).unwrap_or(q.ulohy.len());
            q.ulohy.insert(kam, u);
        }
        drop(q);
        self.spolocne.1.notify_all();
    }

    /// Zruší úlohu: bežiacu zastaví a odoberie, ostatné odoberie hneď (stiahnutá časť ostane na disku).
    pub fn zrus(&self, id: u64) {
        let mut q = self.zamok();
        if let Some(b) = q.bezia.iter_mut().find(|b| b.id == id) {
            b.po = Some(Po::Zrusit);
            b.zrus.store(true, Ordering::SeqCst);
            return;
        }
        if let Some(i) = q.ulohy.iter().position(|u| u.id == id) {
            let u = q.ulohy.remove(i);
            if u.stav != StavUlohy::Hotova {
                let _ = rozpracovane::odober(&self.priecinok_aplikacie, u.kluc());
            }
        }
    }

    /// Odoberie zo zoznamu hotovú alebo chybnú úlohu (súbor ostane).
    pub fn odober(&self, id: u64) {
        let mut q = self.zamok();
        if !q.bezia.iter().any(|b| b.id == id)
            && let Some(i) = q.ulohy.iter().position(|u| u.id == id)
        {
            let u = q.ulohy.remove(i);
            if u.stav != StavUlohy::Hotova {
                let _ = rozpracovane::odober(&self.priecinok_aplikacie, u.kluc());
            }
        }
    }

    /// Vyhradí účet prehrávaču: nové sťahovanie ním nezačne a bežiace sa preruší. Prerušené pokračuje, kde prestalo,
    /// keď vyhradenie zanikne. Nečaká; spojenie dá [`Vyhradenie::spojenie`].
    pub fn vyhrad(&self, ucet: &Ucet) -> Arc<Vyhradenie> {
        let odtlacok = ucet.odtlacok();
        let mut q = self.zamok();
        q.vyhradene.push(odtlacok);
        for b in q.bezia.iter_mut().filter(|b| b.odtlacok == odtlacok && b.po.is_none()) {
            b.po = Some(Po::Vratit);
            b.zrus.store(true, Ordering::SeqCst);
        }
        Arc::new(Vyhradenie { rad: self.spolocne.clone(), odtlacok })
    }

    /// Čaká niektoré sťahovanie na to, kým človek dopozerá?
    pub fn caka_na_prehravac(&self) -> bool {
        let q = self.zamok();
        !q.vyhradene.is_empty()
            && q.ulohy.iter().any(|u| u.stav == StavUlohy::Caka)
            && q.volne(&q.efektivne()).is_empty()
    }

    /// Snímka radu (na obrazovku).
    pub fn snimka(&self) -> Vec<Uloha> {
        self.zamok().ulohy.clone()
    }

    /// Beží niečo (alebo čaká)? – okno podľa toho ukazuje pokrok.
    pub fn pracuje(&self) -> bool {
        self.zamok().ulohy.iter().any(|u| matches!(u.stav, StavUlohy::Caka | StavUlohy::Bezi))
    }

    /// Zastaví bežiace sťahovania (zatvorenie okna) – stav ostane, úloha je medzi rozpracovanými.
    pub fn zastav(&self) {
        let mut q = self.zamok();
        q.koniec = true;
        for b in &mut q.bezia {
            b.po = Some(Po::Pozastavit);
            b.zrus.store(true, Ordering::SeqCst);
        }
        drop(q);
        self.spolocne.1.notify_all();
    }
}

impl Rad {
    /// Zatvorenie okna: zastaví sťahovanie a chvíľu počká, kým vlákno zapíše stav pokračovania (najviac `najviac`).
    pub fn zastav_a_cakaj(&self, najviac: Duration) {
        self.zastav();
        let od = Instant::now();
        while !self.zamok().bezia.is_empty() && od.elapsed() < najviac {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Účet vyhradený prehrávaču ([`Rad::vyhrad`]).
pub struct Vyhradenie {
    rad: Zdielane,
    odtlacok: u64,
}

impl std::fmt::Debug for Vyhradenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Vyhradenie")
    }
}

impl Vyhradenie {
    /// Počká, kým sa zavrie sťahovanie, sonda aj predošlé spojenie prehrávača: účet smie mať naraz len jedno.
    /// `None` = nepodarilo sa do `najviac` alebo prišlo `zrus`.
    pub fn spojenie(self: &Arc<Self>, najviac: Duration, zrus: &AtomicBool) -> Option<Spojenie> {
        let od = Instant::now();
        let mut q = zamkni(&self.rad);
        while q.pouziva_sa(self.odtlacok) {
            if zrus.load(Ordering::SeqCst) || od.elapsed() >= najviac {
                return None;
            }
            q = self.rad.1.wait_timeout(q, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
        }
        q.hraju.push(self.odtlacok);
        Some(Spojenie(self.clone()))
    }
}

fn odober_jeden(v: &mut Vec<u64>, x: u64) {
    if let Some(i) = v.iter().position(|y| *y == x) {
        v.swap_remove(i);
    }
}

impl Drop for Vyhradenie {
    fn drop(&mut self) {
        odober_jeden(&mut zamkni(&self.rad).vyhradene, self.odtlacok);
        self.rad.1.notify_all();
    }
}

/// Otvorené spojenie prehrávača; účet je voľný, až keď zanikne.
#[derive(Debug)]
pub struct Spojenie(Arc<Vyhradenie>);

impl Drop for Spojenie {
    fn drop(&mut self) {
        odober_jeden(&mut zamkni(&self.0.rad).hraju, self.0.odtlacok);
        self.0.rad.1.notify_all();
    }
}

impl Drop for Rad {
    fn drop(&mut self) {
        self.zastav();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn podiel_pokroku() {
        let p = Pokrok { bajtov: 50, celkom: Some(200), ..Pokrok::default() };
        assert_eq!(p.podiel(), Some(0.25));
        let p = Pokrok { segment: 3, segmentov: Some(4), ..Pokrok::default() };
        assert_eq!(p.podiel(), Some(0.75));
        assert_eq!(Pokrok::default().podiel(), None);
    }

    #[test]
    fn titul_pred_stahovanim_bez_tokenu() {
        use lyra_iptv::{PrihlasenieXtream, Relacia};
        use lyra_stiahnutie::{DruhTitulu, TitulKniznice, VolbyArchivu, plan_archivu};
        let p = PrihlasenieXtream::nove("http://iptv.example", "skusobny", "TajneHeslo9");
        let r = Relacia {
            kanal: String::new(),
            zaciatok: 1_798_329_600,
            koniec: Some(1_798_333_200),
            nazov: "SK | Lipka a Javor".into(),
            podnazov: None,
            popis: None,
            kategorie: Vec::new(),
            epizoda: None,
            ikona: None,
            archiv: true,
        };
        let mut plan = plan_archivu(&p, 42, 3, &r, 1_798_340_000, &VolbyArchivu::default()).unwrap();
        let sucet = plan.kontrolny_sucet();
        assert_eq!(plan.kniznica.druh, DruhTitulu::Relacia);
        let mut z = Rozpracovane::novy(
            crate::rozpracovane::Zdroj::Film { id: 1, meno: String::new(), rok: None, pripona: None },
            PathBuf::from("/tmp/x"),
        );
        z.titul = Some(TitulKniznice {
            druh: DruhTitulu::Diel { seria: 2, diel: Some(5) },
            tmdb: Some(77),
            povodny: Some("Linden and Maple".into()),
            ..TitulKniznice::default()
        });
        priprav_titul(Path::new("/nikde"), &mut plan, &z, None);
        assert_eq!(plan.kniznica.druh, DruhTitulu::Diel { seria: 2, diel: Some(5) });
        assert_eq!(plan.nazov, "Lipka a Javor", "bez predpony poskytovateľa");
        assert_eq!(plan.znacky.serial.as_deref(), Some("Lipka a Javor"));
        assert_eq!((plan.znacky.seria, plan.znacky.diel), (Some(2), Some(5)));
        assert_eq!(plan.znacky.tmdb.as_deref(), Some("tv/77"));
        assert_eq!(plan.znacky.povodny_nazov.as_deref(), Some("Linden and Maple"));
        assert_eq!(plan.kontrolny_sucet(), sucet, "rozpracované pokračuje – hlavička plánu sa nemení");
    }
}
