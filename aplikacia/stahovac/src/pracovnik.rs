//! **Pracovník katalógu** (H469) – vlákno na pozadí, ktoré pre okno pýta katalóg Xtream ([`Katalog`]): overenie
//! účtu, stanice, kategórie a položky VOD, hľadanie, detail filmu a seriálu, program EPG a obrázky (logá staníc,
//! plagáty). Okno nikdy nečaká na sieť – pošle [`Poziadavka`] a odpoveď ([`Odpoved`]) príde kanálom; po každej
//! odpovedi pracovník zobudí okno (`zobud` – vo Windows `PostMessageW`).
//!
//! **Šetrne a chladne:** jedna požiadavka naraz (krátke volania API, prednostne z vyrovnávacej pamäte na disku);
//! obrázky majú nižšiu prioritu a okno ich zoznam nahrádza ([`Pracovnik::nastav_obrazky`]) – čo už na obrazovke nie
//! je, sa nesťahuje. Obrázky sa ukladajú na disk (`pamat/obrazky`, meno = odtlačok adresy), takže druhé otvorenie
//! je bez siete. Keď nie je čo robiť, vlákno spí na `Condvar` (žiadne dopytovanie).
//!
//! **História TV programu** ([`HistoriaProgramu`]): každý program stanice sa spojí s uloženým a ostane na disku
//! natrvalo. Program obľúbených a už otvorených staníc si pracovník dopĺňa sám ([`Pracovnik::nastav_historiu`]) – len
//! keď nemá inú prácu, po jednej stanici s rozostupom [`ROZOSTUP_HISTORIE`] a najviac raz za 12 h (pamäť katalógu).

use crate::historia_programu::HistoriaProgramu;
use crate::katalog::{Diely, Film, InfoSerialu, Katalog, Serial, StanicaKatalogu, StavUctu};
use crate::ucet::Ucet;
use lyra_iptv::xtream::DruhObsahu;
use lyra_iptv::{Chyba, FilmXtream, KategoriaXtream, Relacia, bez_diakritiky};
use orchidea_tv::iptv::DruhVod;
use orchidea_tv::s3::Plagat;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

/// Najväčší obrázok (bajty).
const NAJVIAC_OBRAZKA: usize = 4 << 20;
/// Kedy sa obrázok, ktorý sa nepodarilo stiahnuť, skúsi znova.
const OBRAZOK_ZNOVA_S: i64 = 3600;
/// Koľko miesta na disku smú zabrať obrázky.
const OBRAZKY_NAJVIAC: u64 = 300 << 20;
/// Rozostup medzi stanicami pri dopĺňaní histórie programu na pozadí.
pub const ROZOSTUP_HISTORIE: std::time::Duration = std::time::Duration::from_secs(2);
/// Najviac výsledkov hľadania VOD.
const NAJVIAC_VYSLEDKOV: usize = 200;

/// Zobudenie okna (po odpovedi).
pub type Zobud = Arc<dyn Fn() + Send + Sync>;

/// Čí je obrázok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KlucObrazka {
    /// logo stanice (index v zozname staníc)
    Logo(usize),
    /// plagát v mriežke VOD
    Plagat(DruhVod, u64),
    /// veľký plagát v detaile
    Detail(DruhVod, u64),
}

/// Obrázok na stiahnutie: kľúč, adresa a šírka (body × mierka), na ktorú sa zmenší. Šírka 0 = stačí súbor na disku,
/// obrázok si rozloží rozhranie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZiadostObrazka {
    pub kluc: KlucObrazka,
    pub adresa: String,
    pub sirka: usize,
}

/// Položka VOD v zozname (film alebo seriál).
#[derive(Debug, Clone, PartialEq)]
pub enum TitulVod {
    Film(FilmXtream),
    Serial(Serial),
}

impl TitulVod {
    pub fn id(&self) -> u64 {
        match self {
            TitulVod::Film(f) => f.id,
            TitulVod::Serial(s) => s.id,
        }
    }

    pub fn meno(&self) -> &str {
        match self {
            TitulVod::Film(f) => &f.meno,
            TitulVod::Serial(s) => &s.meno,
        }
    }

    pub fn rok(&self) -> Option<u32> {
        match self {
            TitulVod::Film(f) => f.rok,
            TitulVod::Serial(s) => {
                s.rok.as_deref().and_then(|r| r.get(..4)).and_then(|r| r.parse().ok()).filter(|r| *r > 1800)
            }
        }
    }

    pub fn kategorie(&self) -> &[String] {
        match self {
            TitulVod::Film(f) => &f.kategorie,
            TitulVod::Serial(s) => &s.kategorie,
        }
    }

    pub fn plagat(&self) -> Option<&str> {
        match self {
            TitulVod::Film(f) => f.plagat.as_deref(),
            TitulVod::Serial(s) => s.obal.as_deref(),
        }
    }
}

/// Detail titulu.
#[derive(Debug, Clone, PartialEq)]
pub enum DetailTitulu {
    Film(Box<Film>),
    Serial(Box<Diely>),
}

/// Požiadavka okna.
#[derive(Debug, Clone)]
pub enum Poziadavka {
    /// overiť účet (prvé spustenie, zmena účtu); po úspechu pracovník používa tento účet
    Over(Ucet),
    /// zoznam živých staníc a ich kategórie
    Stanice,
    /// kategórie filmov a seriálov
    KategorieVod,
    /// položky kategórie (`None` = všetky); `oblubene` = len tieto id (kategória Obľúbené)
    Polozky {
        druh: DruhVod,
        kategoria: Option<String>,
        oblubene: Option<Vec<u64>>,
    },
    Hladaj(DruhVod, String),
    Detail(DruhVod, u64),
    /// teraz a ďalej pre stanice (index, stream_id)
    Program(Vec<(usize, u64)>),
    /// krátky program jednej stanice pre Živú TV
    PraveBezi(u64),
    /// celý program stanice (archív)
    CelyProgram(usize, u64),
    /// zoznamy sa nabudúce vezmú zo servera
    ObnovVsetko,
    /// overiť osobný token služby sledovania pozretého (`lyra-pozrete`, `GET /auth/me` – jedno krátke volanie)
    OverSluzbu {
        adresa: String,
        token: String,
    },
    /// **H473:** program staníc pre TV program (kľúč stanice, stream_id) – po staniciach, s pamäťou 12 h
    ProgramTv(Vec<(String, u64)>),
    /// **H473:** katalóg trvalých označení staníc (pamäť 7 dní, inak verejná adresa)
    KatalogStanic,
    /// Doplní trvanie snímky súborom ORCHIDEY v priečinku sťahovania (rýchle prepnutie zvuku vo VLC)
    OpravSubory(PathBuf),
    /// **H473:** sonda stôp položky návrhu (kľúč položky, plán) – krátka požiadavka na začiatok súboru
    Sonda(String, Box<lyra_stiahnutie::PlanStiahnutia>),
    /// **H476:** overiť účet na sťahovanie pred uložením (jedno krátke volanie `player_api.php` tým účtom)
    OverStahovanie(Ucet),
}

/// Odpoveď pracovníka.
#[derive(Debug)]
pub enum Odpoved {
    Overenie(Ucet, Result<StavUctu, Chyba>),
    Stanice(Result<(Vec<KategoriaXtream>, Vec<StanicaKatalogu>), Chyba>),
    KategorieVod(Result<(Vec<KategoriaXtream>, Vec<KategoriaXtream>), Chyba>),
    Polozky {
        druh: DruhVod,
        kategoria: Option<String>,
        vysledok: Result<Vec<TitulVod>, Chyba>,
    },
    Vysledky(DruhVod, Vec<TitulVod>),
    Detail(DruhVod, u64, Result<DetailTitulu, Chyba>),
    /// stanica (index), relácia teraz a ďalej
    Program(usize, Box<(Option<Relacia>, Option<Relacia>)>),
    /// krátky program stanice (`stream_id`) pre Živú TV
    PraveBezi(u64, Vec<Relacia>),
    CelyProgram(usize, Result<Vec<Relacia>, Chyba>),
    Obrazok(KlucObrazka, Plagat),
    /// obrázok je v pamäti na disku
    ObrazokNaDisku,
    /// výsledok overenia služby sledovania (`Err` = text bez adresy a tokenu)
    Sluzba(Result<(), String>),
    /// H473: program stanice pre TV program (kľúč stanice; s históriou z disku); `false` = server program nedal
    /// a relácie sú len z histórie
    ProgramTv(String, Vec<Relacia>, bool),
    /// H473: katalóg staníc (`None` = nie je ani v pamäti, ani zo siete)
    KatalogStanic(Option<Box<orchidea_tvprogram::KatalogStanic>>),
    /// koľko súborov sa opravilo
    OpraveneSubory(usize),
    /// H473: výsledok sondy stôp (kľúč položky; chyba bez adresy)
    Sonda(String, Result<lyra_stiahnutie::SondaStop, String>),
    /// H476: výsledok overenia účtu na sťahovanie
    OverenieStahovania(Ucet, Result<StavUctu, Chyba>),
}

#[derive(Default)]
struct Fronta {
    prace: VecDeque<Poziadavka>,
    obrazky: VecDeque<ZiadostObrazka>,
    /// stanice, ktorých program okno práve ukazuje
    program_tv: VecDeque<(String, u64)>,
    /// stanice v Živej TV, pri ktorých treba zistiť, čo práve beží
    prave_bezi: VecDeque<u64>,
    /// stanice, ktorých história programu sa doplní, keď nie je iná práca
    historia: VecDeque<u64>,
    koniec: bool,
}

/// Rúčka pracovníka v okne.
pub struct Pracovnik {
    fronta: Arc<(Mutex<Fronta>, Condvar)>,
    pub odpovede: Receiver<Odpoved>,
    vlakno: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Pracovnik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pracovnik")
    }
}

/// Teraz a ďalej z programu v čase `teraz`.
pub fn teraz_a_dalej(v: &[Relacia], teraz: i64) -> (Option<Relacia>, Option<Relacia>) {
    let i = v.iter().rposition(|r| r.zaciatok <= teraz && r.koniec.is_none_or(|k| k > teraz));
    match i {
        Some(i) => (Some(v[i].clone()), v.get(i + 1).cloned()),
        None => (None, v.iter().find(|r| r.zaciatok > teraz).cloned()),
    }
}

/// Overenie tokenu služby sledovania pozretého (klient `lyra-pozrete`; HTTPS s overením servera podľa koreňov
/// Mozilly). Chyba je text bez adresy a tokenu (`lyra_pozrete::Chyba` ich nevypíše).
fn over_sluzbu(adresa: &str, token: &str, teraz: i64) -> Result<(), String> {
    let overenie: Option<Box<dyn orchidea_siet::tls::Overovac + Send + Sync>> =
        Some(Box::new(orchidea_siet::x509::Overenie::mozilla(teraz).0));
    let mut k = lyra_pozrete::Klient::cez_siet(adresa, Some(token), overenie).map_err(|e| e.to_string())?;
    match k.ja() {
        Ok(_) => Ok(()),
        Err(e) if e.neprihlasene() => Err("služba odmietla token – skontroluj ho".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Priečinok pamäte nerastie donekonečna: nad `strop` bajtov sa najstaršie zmažú, kým neostanú tri štvrtiny.
pub(crate) fn uprac_subory(priecinok: &Path, strop: u64) {
    let Ok(d) = std::fs::read_dir(priecinok) else { return };
    let mut v: Vec<_> = d
        .flatten()
        .filter_map(|s| {
            let m = s.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((m.modified().ok()?, m.len(), s.path()))
        })
        .collect();
    let mut spolu: u64 = v.iter().map(|s| s.1).sum();
    if spolu <= strop {
        return;
    }
    v.sort();
    for (_, n, cesta) in v {
        if spolu <= strop / 4 * 3 {
            break;
        }
        if std::fs::remove_file(cesta).is_ok() {
            spolu -= n;
        }
    }
}

/// Odtlačok adresy obrázka – meno súboru v pamäti obrázkov.
pub(crate) fn subor_obrazka(priecinok: &Path, adresa: &str) -> PathBuf {
    priecinok.join(format!("{:016x}.obr", lyra_stiahnutie::plan::fnv1a(adresa.as_bytes())))
}

struct Stav {
    katalog: Option<Katalog>,
    pamat: PathBuf,
    hodiny: fn() -> i64,
    /// tituly zo zoznamov (detail potrebuje príponu a meno)
    filmy: HashMap<u64, FilmXtream>,
    serialy: HashMap<u64, Serial>,
    /// história programu na disku a mená staníc (podľa mena je uložená)
    historia: HistoriaProgramu,
    mena: HashMap<u64, String>,
    /// krátky program v RAM: stream_id → (kedy, relácie)
    program: HashMap<u64, (i64, Vec<Relacia>)>,
    /// H473: sieť pre sondu stôp a verejný katalóg staníc (mimo účtu)
    siet: Option<crate::siet::SietOrchidea>,
    /// obrázky, ktoré sa nepodarilo stiahnuť, a kedy
    nepodarene: HashMap<String, i64>,
    /// kedy sa pre Živú TV bral krátky program stanice
    prave_bezi: HashMap<u64, i64>,
}

impl Stav {
    /// Program stanice zo servera (alebo z pamäte) spojený s históriou na disku; pri chybe len história a chyba.
    fn program_s_historiou(&mut self, id: u64) -> (Vec<Relacia>, Option<Chyba>) {
        let teraz = (self.hodiny)();
        let r = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None)).and_then(|k| k.program(id));
        if !self.mena.contains_key(&id)
            && let Some(k) = self.katalog.as_mut()
        {
            // zoznam staníc je v pamäti katalógu (12 h)
            self.mena = k.stanice().unwrap_or_default().into_iter().map(|s| (s.id, s.meno)).collect();
        }
        let (novy, chyba) = match r {
            Ok(v) => (v, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let v = match self.mena.get(&id) {
            Some(m) => self.historia.dopln(m, &novy, teraz),
            None => novy,
        };
        (v, chyba)
    }

    fn tituly(&mut self, druh: DruhVod, kategoria: Option<&str>) -> Result<Vec<TitulVod>, Chyba> {
        let k = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None))?;
        Ok(match druh {
            DruhVod::Filmy => {
                let v = k.filmy(kategoria)?;
                for f in &v {
                    self.filmy.insert(f.id, f.clone());
                }
                v.into_iter().map(TitulVod::Film).collect()
            }
            DruhVod::Serialy => {
                let v = k.serialy(kategoria)?;
                for s in &v {
                    self.serialy.insert(s.id, s.clone());
                }
                v.into_iter().map(TitulVod::Serial).collect()
            }
        })
    }

    fn vybav(&mut self, p: Poziadavka) -> Vec<Odpoved> {
        let teraz = (self.hodiny)();
        match p {
            Poziadavka::Over(u) => {
                let mut k = Katalog::novy(&u, &self.pamat);
                k.hodiny = self.hodiny;
                let r = k.over_ucet();
                // sieť zlyhala, no účet je známy – zoznamy z pamäte sa dajú prezerať (nie pri odmietnutí)
                if !matches!(r, Err(Chyba::Prihlasenie(_))) {
                    self.katalog = Some(k);
                    self.filmy.clear();
                    self.serialy.clear();
                    self.program.clear();
                }
                vec![Odpoved::Overenie(u, r)]
            }
            Poziadavka::Stanice => {
                let r = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None)).and_then(|k| {
                    // kategórie nie sú nutné – bez nich jedna skupina Všetky
                    let kat = k.kategorie(DruhObsahu::Zive).unwrap_or_default();
                    Ok((kat, k.stanice()?))
                });
                if let Ok((_, s)) = &r {
                    self.mena = s.iter().map(|s| (s.id, s.meno.clone())).collect();
                }
                vec![Odpoved::Stanice(r)]
            }
            Poziadavka::KategorieVod => {
                let r = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None)).and_then(|k| {
                    let f = k.kategorie(DruhObsahu::Filmy)?;
                    let s = k.kategorie(DruhObsahu::Serialy).unwrap_or_default();
                    Ok((f, s))
                });
                vec![Odpoved::KategorieVod(r)]
            }
            Poziadavka::Polozky { druh, kategoria, oblubene } => {
                let vysledok = match &oblubene {
                    Some(ids) => self.tituly(druh, None).map(|v| {
                        // v poradí pridania do Obľúbených
                        ids.iter().filter_map(|id| v.iter().find(|t| t.id() == *id).cloned()).collect()
                    }),
                    None => self.tituly(druh, kategoria.as_deref()),
                };
                vec![Odpoved::Polozky { druh, kategoria, vysledok }]
            }
            Poziadavka::Hladaj(druh, text) => {
                let slova: Vec<String> =
                    bez_diakritiky(&text).split_whitespace().map(str::to_string).collect();
                let v = self.tituly(druh, None).unwrap_or_default();
                let najdene: Vec<TitulVod> = v
                    .into_iter()
                    .filter(|t| {
                        let m = bez_diakritiky(t.meno());
                        !slova.is_empty() && slova.iter().all(|w| m.contains(w.as_str()))
                    })
                    .take(NAJVIAC_VYSLEDKOV)
                    .collect();
                vec![Odpoved::Vysledky(druh, najdene)]
            }
            Poziadavka::Detail(druh, id) => vec![Odpoved::Detail(druh, id, self.detail(druh, id))],
            Poziadavka::Program(stanice) => {
                let mut v = Vec::new();
                for (i, id) in stanice {
                    let cerstvy = self.program.get(&id).is_some_and(|(kedy, _)| teraz - kedy < 1800);
                    if !cerstvy {
                        let Some(k) = self.katalog.as_mut() else { break };
                        // jedna stanica bez programu nezastaví ostatné
                        let r = k.kratky_program(id).unwrap_or_default();
                        self.program.insert(id, (teraz, r));
                    }
                    let (t, d) = teraz_a_dalej(&self.program[&id].1, teraz);
                    v.push(Odpoved::Program(i, Box::new((t, d))));
                }
                v
            }
            Poziadavka::PraveBezi(id) => {
                let Some(k) = self.katalog.as_mut() else { return Vec::new() };
                // okno sa mohlo spýtať znova, kým bola odpoveď na ceste
                if self.prave_bezi.get(&id).is_some_and(|kedy| (0..60).contains(&(teraz - kedy))) {
                    return Vec::new();
                }
                self.prave_bezi.insert(id, teraz);
                // stanica bez programu je prázdny zoznam, znova sa na ňu okno spýta až po čase
                vec![Odpoved::PraveBezi(id, k.kratky_program(id).unwrap_or_default())]
            }
            Poziadavka::CelyProgram(i, id) => {
                let (v, chyba) = self.program_s_historiou(id);
                vec![Odpoved::CelyProgram(i, chyba.filter(|_| v.is_empty()).map_or(Ok(v), Err))]
            }
            Poziadavka::OverSluzbu { adresa, token } => {
                vec![Odpoved::Sluzba(over_sluzbu(&adresa, &token, teraz))]
            }
            Poziadavka::ProgramTv(stanice) => {
                let mut v = Vec::new();
                for (kluc, id) in stanice {
                    if self.katalog.is_none() {
                        break;
                    }
                    // pamäť na disku 12 h (Katalog::program); jedna stanica bez programu nezastaví ostatné
                    let (r, chyba) = self.program_s_historiou(id);
                    v.push(Odpoved::ProgramTv(kluc, r, chyba.is_none()));
                }
                v
            }
            Poziadavka::KatalogStanic => {
                let siet = self.siet.get_or_insert_with(crate::siet::SietOrchidea::nova);
                let k = crate::katalog_stanic::nacitaj_katalog(&self.pamat, teraz, &mut |a| {
                    crate::katalog_stanic::stiahni_verejne(siet, a)
                });
                vec![Odpoved::KatalogStanic(k.map(Box::new))]
            }
            Poziadavka::OpravSubory(p) => vec![Odpoved::OpraveneSubory(oprav_subory(&p, 0))],
            Poziadavka::Sonda(kluc, plan) => {
                let siet = self.siet.get_or_insert_with(crate::siet::SietOrchidea::nova);
                vec![Odpoved::Sonda(kluc, crate::sonda::sonda_planu(siet, &plan))]
            }
            Poziadavka::OverStahovanie(u) => {
                // vlastná pamäť účtu (ako pri prevode položiek) – nič sa neukladá, overenie je vždy zo servera
                let p = self.pamat.join("ucty").join(format!("{:016x}", u.odtlacok()));
                let mut k = Katalog::novy(&u, &p);
                k.hodiny = self.hodiny;
                let r = k.over_ucet();
                vec![Odpoved::OverenieStahovania(u, r)]
            }
            Poziadavka::ObnovVsetko => {
                if let Some(k) = self.katalog.as_mut() {
                    k.obnov_vsetko();
                }
                self.program.clear();
                self.prave_bezi.clear();
                Vec::new()
            }
        }
    }

    fn detail(&mut self, druh: DruhVod, id: u64) -> Result<DetailTitulu, Chyba> {
        match druh {
            DruhVod::Filmy => {
                if !self.filmy.contains_key(&id) {
                    self.tituly(druh, None)?;
                }
                let f = self
                    .filmy
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| Chyba::Odpoved("film nie je v zozname".into()))?;
                let k = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None))?;
                let mut d = k.film(&f)?;
                // prípona a plagát zo zoznamu, keď ich detail nemá
                d.film.pripona = d.film.pripona.or(f.pripona);
                d.plagat = d.plagat.or(f.plagat);
                Ok(DetailTitulu::Film(Box::new(d)))
            }
            DruhVod::Serialy => {
                if !self.serialy.contains_key(&id) {
                    self.tituly(druh, None)?;
                }
                let s = self
                    .serialy
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| Chyba::Odpoved("seriál nie je v zozname".into()))?;
                let k = self.katalog.as_mut().ok_or(Chyba::Prihlasenie(None))?;
                let mut d = k.diely(&s)?;
                if d.info.obal.is_none() {
                    d.info = InfoSerialu { obal: s.obal.clone(), ..d.info };
                }
                Ok(DetailTitulu::Serial(Box::new(d)))
            }
        }
    }

    /// Obrázok z pamäte na disku, inak zo siete (a uloží sa); zmenšený na šírku.
    fn obrazok(&mut self, z: &ZiadostObrazka) -> Option<Odpoved> {
        let priecinok = self.pamat.join("obrazky");
        let subor = subor_obrazka(&priecinok, &z.adresa);
        let bajty = match std::fs::read(&subor) {
            Ok(b) if !b.is_empty() => b,
            _ => {
                let teraz = (self.hodiny)();
                if self.nepodarene.get(&z.adresa).is_some_and(|k| teraz - k < OBRAZOK_ZNOVA_S) {
                    return None;
                }
                let Ok(b) = self.katalog.as_mut()?.obrazok(&z.adresa, NAJVIAC_OBRAZKA) else {
                    self.nepodarene.insert(z.adresa.clone(), teraz);
                    return None;
                };
                let _ = std::fs::create_dir_all(&priecinok);
                let _ = std::fs::write(&subor, &b);
                b
            }
        };
        if z.sirka == 0 {
            return Some(Odpoved::ObrazokNaDisku);
        }
        let p = orchidea_tv::s3::plagat::plagat_z_bajtov(&bajty, z.sirka)?;
        Some(Odpoved::Obrazok(z.kluc.clone(), p))
    }
}

impl Pracovnik {
    /// Spustí vlákno; `ucet` = známy účet (inak čaká na [`Poziadavka::Over`]), `pamat` = priečinok pamäte.
    pub fn spusti(ucet: Option<&Ucet>, pamat: &Path, hodiny: fn() -> i64, zobud: Zobud) -> Pracovnik {
        let fronta: Arc<(Mutex<Fronta>, Condvar)> = Arc::default();
        let (tx, rx): (Sender<Odpoved>, Receiver<Odpoved>) = channel();
        let mut stav = Stav {
            katalog: ucet.map(|u| {
                let mut k = Katalog::novy(u, pamat);
                k.hodiny = hodiny;
                k
            }),
            pamat: pamat.to_path_buf(),
            hodiny,
            filmy: HashMap::new(),
            serialy: HashMap::new(),
            program: HashMap::new(),
            historia: HistoriaProgramu::vedla_pamate(pamat),
            mena: HashMap::new(),
            nepodarene: HashMap::new(),
            prave_bezi: HashMap::new(),
            siet: None,
        };
        let f = fronta.clone();
        let mut historia_od = std::time::Instant::now();
        let vlakno = std::thread::Builder::new()
            .name("katalog".into())
            .spawn(move || {
                uprac_subory(&stav.pamat.join("obrazky"), OBRAZKY_NAJVIAC);
                loop {
                    let (praca, obrazok, historia) = {
                        let (m, cv) = &*f;
                        let mut q = m.lock().unwrap_or_else(|e| e.into_inner());
                        while !q.koniec
                            && q.prace.is_empty()
                            && q.program_tv.is_empty()
                            && q.prave_bezi.is_empty()
                            && q.obrazky.is_empty()
                        {
                            if q.historia.is_empty() {
                                q = cv.wait(q).unwrap_or_else(|e| e.into_inner());
                                continue;
                            }
                            // história programu len bez inej práce a s rozostupom
                            let cakat = ROZOSTUP_HISTORIE.saturating_sub(historia_od.elapsed());
                            if cakat.is_zero() {
                                break;
                            }
                            q = cv.wait_timeout(q, cakat).unwrap_or_else(|e| e.into_inner()).0;
                        }
                        if q.koniec {
                            return;
                        }
                        if let Some(p) = q.prace.pop_front() {
                            (Some(p), None, None)
                        } else if let Some(s) = q.program_tv.pop_front() {
                            (Some(Poziadavka::ProgramTv(vec![s])), None, None)
                        } else if let Some(id) = q.prave_bezi.pop_front() {
                            (Some(Poziadavka::PraveBezi(id)), None, None)
                        } else if let Some(o) = q.obrazky.pop_front() {
                            (None, Some(o), None)
                        } else {
                            (None, None, q.historia.pop_front())
                        }
                    };
                    if let Some(id) = historia {
                        // len zápis na disk – okno program dostane, keď si ho vypýta
                        let _ = stav.program_s_historiou(id);
                        historia_od = std::time::Instant::now();
                        continue;
                    }
                    let mut odpovede = Vec::new();
                    if let Some(p) = praca {
                        odpovede = stav.vybav(p);
                    } else if let Some(z) = obrazok {
                        odpovede.extend(stav.obrazok(&z));
                    }
                    if odpovede.is_empty() {
                        continue;
                    }
                    for o in odpovede {
                        if tx.send(o).is_err() {
                            return;
                        }
                    }
                    zobud();
                }
            })
            .ok();
        Pracovnik { fronta, odpovede: rx, vlakno }
    }

    /// Pridá požiadavku (pred obrázkami).
    pub fn poziadaj(&self, p: Poziadavka) {
        let (m, cv) = &*self.fronta;
        m.lock().unwrap_or_else(|e| e.into_inner()).prace.push_back(p);
        cv.notify_one();
    }

    /// Nahradí zoznam obrázkov, ktoré ešte nezačali (čo už na obrazovke nie je, sa nesťahuje).
    pub fn nastav_obrazky(&self, v: Vec<ZiadostObrazka>) {
        let (m, cv) = &*self.fronta;
        m.lock().unwrap_or_else(|e| e.into_inner()).obrazky = v.into();
        cv.notify_one();
    }

    /// Pridá obrázky na koniec zoznamu (detail – popri mriežke).
    pub fn pridaj_obrazky(&self, v: Vec<ZiadostObrazka>) {
        let (m, cv) = &*self.fronta;
        let mut q = m.lock().unwrap_or_else(|e| e.into_inner());
        for z in v {
            if !q.obrazky.contains(&z) {
                q.obrazky.push_front(z);
            }
        }
        cv.notify_one();
    }

    /// Nahradí zoznam staníc, ktorých program treba (čo už na obrazovke nie je, sa servera nepýta).
    pub fn nastav_program_tv(&self, v: Vec<(String, u64)>) {
        let (m, cv) = &*self.fronta;
        m.lock().unwrap_or_else(|e| e.into_inner()).program_tv = v.into();
        cv.notify_one();
    }

    /// Stanice (`stream_id`), pri ktorých okno potrebuje vedieť, čo práve beží (nahradí predošlý zoznam).
    pub fn nastav_prave_bezi(&self, v: Vec<u64>) {
        let (m, cv) = &*self.fronta;
        m.lock().unwrap_or_else(|e| e.into_inner()).prave_bezi = v.into();
        cv.notify_one();
    }

    /// Stanice (`stream_id`), ktorých história programu sa má doplniť na pozadí (nahradí predošlý zoznam).
    pub fn nastav_historiu(&self, v: Vec<u64>) {
        let (m, cv) = &*self.fronta;
        m.lock().unwrap_or_else(|e| e.into_inner()).historia = v.into();
        cv.notify_one();
    }

    /// Je pracovník bez práce (skúšky)?
    pub fn necinny(&self) -> bool {
        let q = self.fronta.0.lock().unwrap_or_else(|e| e.into_inner());
        q.prace.is_empty() && q.program_tv.is_empty() && q.obrazky.is_empty()
    }
}

impl Drop for Pracovnik {
    fn drop(&mut self) {
        {
            let (m, cv) = &*self.fronta;
            m.lock().unwrap_or_else(|e| e.into_inner()).koniec = true;
            cv.notify_all();
        }
        // vlákno môže práve čakať na sieť – nečaká sa naň (skončí po odpovedi)
        drop(self.vlakno.take());
    }
}

/// Opraví súbory MKV v priečinku a podpriečinkoch; vráti počet opravených. Cudzie a novšie súbory sa nemenia.
fn oprav_subory(p: &Path, hlbka: u32) -> usize {
    use lyra_stiahnutie::oprava::{VysledokOpravy, oprav_trvanie_snimky};
    let Ok(v) = std::fs::read_dir(p) else { return 0 };
    v.flatten()
        .map(|e| {
            let c = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                return if hlbka < 6 { oprav_subory(&c, hlbka + 1) } else { 0 };
            }
            let mkv = c.extension().is_some_and(|x| x.eq_ignore_ascii_case("mkv"));
            usize::from(mkv && oprav_trvanie_snimky(&c) == Ok(VysledokOpravy::Opravene))
        })
        .sum()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn teraz_dalej() {
        let r = |z, k, n: &str| crate::katalog::relacia(z, Some(k), n, false);
        let v = vec![r(100, 200, "a"), r(200, 300, "b"), r(300, 400, "c")];
        let (t, d) = teraz_a_dalej(&v, 250);
        assert_eq!((t.unwrap().nazov, d.unwrap().nazov), ("b".to_string(), "c".to_string()));
        let (t, d) = teraz_a_dalej(&v, 50);
        assert_eq!((t, d.unwrap().nazov), (None, "a".to_string()));
        assert_eq!(teraz_a_dalej(&v, 500), (None, None));
        assert!(subor_obrazka(Path::new("x"), "http://a/b.png").to_string_lossy().ends_with(".obr"));
    }

    #[test]
    fn stare_obrazky_uvolnia_miesto() {
        let d = std::env::temp_dir().join(format!("orchidea-obrazky-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..10u64 {
            let c = d.join(format!("{i}.obr"));
            std::fs::write(&c, [0; 100]).unwrap();
            let kedy = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + i);
            std::fs::File::options().write(true).open(&c).unwrap().set_modified(kedy).unwrap();
        }
        let ostalo = || (0..10).filter(|i| d.join(format!("{i}.obr")).exists()).collect::<Vec<_>>();
        uprac_subory(&d, 1000);
        assert_eq!(ostalo().len(), 10);
        uprac_subory(&d, 800);
        assert_eq!(ostalo(), [4, 5, 6, 7, 8, 9]);
        uprac_subory(&d.join("nie je"), 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
