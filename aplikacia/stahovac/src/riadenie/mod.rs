//! **Riadenie okna ORCHIDEA** (H469) – prenosná logika aplikácie pre Windows bez okna: obrazovky IPTV
//! z krabičky (balík `orchidea-tv`: pridanie zdroja, Živá TV s Filmami a Seriálmi, detail, archív stanice) a sekcie
//! aplikácie (Na stiahnutie – návrh k stiahnutiu, Sťahovanie, Nastavenia – [`Sekcia`]), klávesy ako diaľkový ovládač, údaje z katalógu ([`Pracovnik`] na pozadí) a rad sťahovaní
//! ([`Rad`]). Okno (Windows – [`crate::okno_win`]) len podáva klávesy a myš a ukazuje obraz z [`Riadenie::vykresli`];
//! skúšky na Linuxe idú priamo nad touto vrstvou.
//!
//! ```text
//! kláves ─▶ Riadenie::kluc ─▶ obrazovka C (udalost) ─▶ príkaz ─▶ Pracovnik (katalóg) / Rad (sťahovanie)
//!                                                                     │ odpoveď + zobudenie okna
//! okno ◀── Riadenie::vykresli ◀── Riadenie::spracuj ◀─────────────────┘
//! ```
//!
//! **Prehrávanie zatiaľ nie** (príde s plnou aplikáciou): OK na stanici s archívom otvorí archív (dni a relácie),
//! inak hlásenie; detail filmu a seriálu má Stiahnuť. **Stiahnuť** pridá titul do **návrhu k stiahnutiu**; sťahuje
//! sa až odtiaľ (Stiahnuť všetko alebo Stiahnuť teraz) – po jednom v rade. **Chladné:** nič sa nekreslí naprázdno – obraz sa obnoví
//! len po klávese, myši alebo odpovedi; jediný časovač je jednorazový pokoj ľavého menu ([`Riadenie::pokoj_ms`]).
//! Heslo je len v [`Ucet`] (v pamäti) – nikdy na obrazovke ani v denníku.

mod akcie;
mod filmy;
mod hladanie;
mod karty;
mod kinovna;
mod lyra;
mod most;
pub mod pc;
mod prave_bezi;
mod prehravanie;
mod spojenie;
mod stiahnute;
mod tituly;
mod tvprogram;
mod ucty;
pub mod udaje;
mod vymena;
mod zhliadnutie;

use crate::katalog::StanicaKatalogu;
use crate::miesta::Miesta;
use crate::nastavenia::Nastavenia;
use crate::pracovnik::{
    DetailTitulu, KlucObrazka, Odpoved, Poziadavka, Pracovnik, TitulVod, ZiadostObrazka, Zobud,
};
use crate::rad::{Rad, Stahovac, StavUlohy};
use crate::rozpracovane::{self, Zdroj};
use crate::ucet::Ucet;
use lyra_iptv::{Chyba, Relacia};
use lyra_stiahnutie::plan_filmu;
use orchidea_tv::Kluc;
use orchidea_tv::iptv::{
    ArchivStanice, ChybaIptv, ChybaZdroja, DetailVod, DruhChybyIptv, DruhVod, DruhZdroja,
    KATEGORIA_OBLUBENYCH, ObrazovkaStahovania, PolozkaVod, PridanieZdroja, PrikazArchivu, PrikazChybyIptv,
    PrikazDetailuVod, PrikazStahovania, PrikazStanic, PrikazZdroja, StavZdroja, UdalostDetailuVod,
    UdalostStanic, UdalostVod, UdalostZdroja, ZadanyZdroj, ZalozkaStahovania, ZiadostVod, ZivaTv,
};
use orchidea_tv::kreslenie::Vzhlad;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::Mys;
use orchidea_tv::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{MeraniaObrazovky, StupnicaTv, VelkostPisma};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use udaje::{Oblubene, Volba};

/// Súbor návrhu k stiahnutiu v priečinku aplikácie (tvar ako rozpracované – bez adries a hesiel).
pub const SUBOR_NAVRHU: &str = "navrh.txt";

/// **Sekcie aplikácie ORCHIDEA** v ľavom menu: IPTV (Živá TV, Filmy, Seriály, Hľadať, Obľúbené, História) a sekcie
/// aplikácie – Na stiahnutie (návrh k stiahnutiu), Sťahovanie, Nastavenia. Ďalšia sekcia (TV program, Kinovňa, LÝRA)
/// sa pridá ako položka menu (`orchidea_tv::iptv::CastIptv` a príkaz `PrikazStanic`), variant tu a obrazovka
/// v [`Riadenie`] – zvyšok (klávesy, kreslenie, zásobník Späť) je spoločný.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sekcia {
    Iptv,
    /// H473: TV program (Večernica)
    TvProgram,
    NavrhKStiahnutiu,
    Stahovanie,
    Nastavenia,
}

/// Plocha obrazoviek TV v bodoch (16 : 9); okno ju zmenší alebo zväčší a vycentruje.
pub const PLOCHA: (f32, f32) = (1920.0, 1080.0);

/// Čo potrebuje riadenie od hostiteľa.
pub struct Prostredie {
    /// priečinok aplikácie (nastavenia, pamäť, rozpracované, denník)
    pub priecinok: PathBuf,
    /// uložený účet (Windows DPAPI), inak prvé spustenie
    pub ucet: Option<Ucet>,
    pub hodiny: fn() -> i64,
    /// posun miestneho času v minútach
    pub pasmo_min: i32,
    /// uloženie účtu po overení (Windows: DPAPI); chyba sa len ohlási
    pub uloz_ucet: fn(&Ucet, &Path) -> std::io::Result<()>,
    pub stahovac: Stahovac,
    /// hostiteľ má vlastný výber priečinka (Windows) – inak sa cesta píše
    pub vyber_priecinka: bool,
    /// tajné údaje nastavení – tokeny (Windows: DPAPI, [`crate::tajne::DPAPI`])
    pub tajne: crate::tajne::UloziskoTajnych,
    /// H476: účty na sťahovanie (Windows: DPAPI, [`crate::ucty_stahovania::DPAPI`])
    pub ucty: crate::ucty_stahovania::UloziskoUctov,
    /// verejné stránky staníc ([`crate::verejny_program::zo_siete`])
    pub verejne: crate::verejny_program::Stiahni,
    /// len vymyslené údaje ([`crate::testovaci`])
    pub testovaci: bool,
}

impl std::fmt::Debug for Prostredie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Prostredie(účet {})", if self.ucet.is_some() { "áno" } else { "nie" })
    }
}

/// Žiadosť riadenia na okno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZiadostOkna {
    /// otvoriť priečinok v Prieskumníkovi a označiť súbor
    UkazSubor(PathBuf),
    /// výber priečinka sťahovania (začať v tomto)
    VyberPriecinok(PathBuf),
    /// výber priečinka s hudbou (začať v tomto)
    VyberHudbu(PathBuf),
    /// pustiť v prehrávači tento odkaz (rad skladieb začal hrať)
    Prehraj(String),
    /// po hrajúcej skladbe má hrať niečo iné, než mohol mať prehrávač pripravené
    ZmenaRadu,
    /// hudba hneď takto: vyrovnať hlasitosť, ladiť na 432 Hz
    ZvukHudby(bool, bool),
    /// stránka chce stĺpce vizualizéra, alebo už nie
    Vizualizer(bool),
    /// H486: text do schránky (Ctrl+C v poli, Kopírovať názov) – nikdy heslo ani adresa prúdu
    Kopiruj(String),
}

/// Udalosť myši z okna (body plochy sa prepočítajú v riadení).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MysOkna {
    Pohyb {
        x: f32,
        y: f32,
    },
    Klik {
        x: f32,
        y: f32,
    },
    /// kladné = nadol, v zárezoch
    Koliesko(i32),
}

enum Obrazovka {
    /// načítavanie (pred prvým zoznamom staníc)
    Uvod,
    /// pridanie zdroja; `true` = zmena účtu (Späť sa vráti)
    Pridanie(Box<PridanieZdroja>, bool),
    Chyba(Box<ChybaIptv>),
    Ziva(Box<ZivaTv>),
    Detail(Box<DetailVod>),
    /// archív stanice (index stanice)
    Archiv(Box<ArchivStanice>, usize),
    Stahovanie(Box<ObrazovkaStahovania>),
    Zadanie(Box<ZadanieTextu>, Volba),
    /// H473: TV program, výber stôp položky návrhu (kľúč položky), nastavenia TV programu
    TvProgram(Box<orchidea_tv::tvprogram::ObrazovkaTvProgramu>),
    Stopy(Box<orchidea_tv::tvprogram::ObrazovkaStop>, String),
    VolbyTv(Box<orchidea_tv::tvprogram::ObrazovkaVolieb>),
    /// H476: účty na sťahovanie (`None` = zoznam, `Some(i)` = voľby účtu i), potvrdenie odstránenia, pridanie účtu
    /// (`Some(i)` = zmena údajov účtu i)
    Ucty(Box<orchidea_tv::tvprogram::ObrazovkaVolieb>, Option<usize>),
    Odstranit(Box<orchidea_tv::otazka::Otazka>, usize),
    PridanieStahovania(Box<PridanieZdroja>, Option<usize>),
}

/// Riadenie aplikácie.
pub struct Riadenie {
    testovaci: bool,
    st: StupnicaTv,
    obrazovka: Obrazovka,
    spat: Vec<Obrazovka>,
    pracovnik: Pracovnik,
    rad: Rad,
    ucet: Option<Ucet>,
    /// účet, ktorý sa práve overuje z obrazovky pridania
    overovany: bool,
    priecinok: PathBuf,
    nastavenia: Nastavenia,
    hodiny: fn() -> i64,
    pasmo_min: i32,
    posun_servera_min: i32,
    /// ktorá adresa živých staníc účtu funguje: 0 súvislý prúd, 1 HLS
    adresa_stanic: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    uloz_ucet: fn(&Ucet, &Path) -> std::io::Result<()>,
    vyber_priecinka: bool,
    menovka: String,
    stanice: Vec<StanicaKatalogu>,
    tituly: BTreeMap<(DruhVod, u64), TitulVod>,
    vod_udaje: Option<orchidea_tv::iptv::UdajeVod>,
    vod_caka: bool,
    /// filmy a seriály pre nové rozhranie
    filmy: filmy::Filmy,
    prave_bezi: prave_bezi::PraveBezi,
    cakajuci_detail: Option<(DruhVod, u64)>,
    detail: Option<(DruhVod, u64, DetailTitulu)>,
    archiv: Option<(usize, Vec<Relacia>)>,
    oblubene: Oblubene,
    /// návrh k stiahnutiu (súbor `navrh.txt`, bez adries)
    navrh: Vec<udaje::PolozkaNavrhu>,
    /// H473: označené relácie TV programu (`vyber-relacii.json`), nastavenia TV programu, program po staniciach,
    /// katalóg trvalých označení staníc a trvalé označenie staníc služby (kľúč → označenie)
    oznacene: orchidea_tvprogram::Oznacene,
    /// relácie vybrané na pozeranie
    zhliadnutie: orchidea_tvprogram::Oznacene,
    nastavenia_tv: orchidea_tvprogram::NastaveniaTvProgramu,
    program_tv: std::collections::HashMap<String, Vec<orchidea_tvprogram::Relacia>>,
    /// program od poskytovateľa tak, ako prišiel; `program_tv` je doplnený z Večernice
    program_sluzby: std::collections::HashMap<String, Vec<orchidea_tvprogram::Relacia>>,
    program_vecernice: crate::program_vecernice::ProgramVecernice,
    /// verejné stránky staníc, keď divák nemá IPTV: sťahovanie a zložený program
    verejne_stranky: crate::verejny_program::VerejnyProgram,
    program_verejny: crate::program_vecernice::ProgramVecernice,
    /// koľko stránok čaká na čitateľa a či sa nedá načítať nič (rozhranie sa to dozvie ako zmenu)
    stranky_cakaju: (usize, bool),
    zobud: Zobud,
    /// stanice, ktorým server program nedal – kedy sa ho smie okno spýtať znova
    program_tv_znova: std::collections::HashMap<String, i64>,
    spojenie: spojenie::Spojenie,
    /// kedy sa naposledy zadalo dopĺňanie histórie programu na pozadí
    historia_zadana: i64,
    katalog_stanic: Option<orchidea_tvprogram::KatalogStanic>,
    katalog_vyziadany: bool,
    /// katalóg už odpovedal (aj keď sa nepodarilo ho získať)
    katalog_prisiel: bool,
    trvale: Vec<(String, String)>,
    /// kľúče položiek návrhu, ktoré vznikli z označenia v TV programe
    z_tv_programu: std::collections::HashSet<String>,
    /// H473: výsledky sondy stôp (kľúč položky) a posledná chyba sondy
    sondy: std::collections::HashMap<String, lyra_stiahnutie::SondaStop>,
    chyby_sond: std::collections::HashMap<String, String>,
    /// položka, ktorej stopy sa práve zisťujú (naraz najviac jedna)
    sonda_zadana: Option<String>,
    tajne: crate::tajne::UloziskoTajnych,
    token_sluzby: Option<String>,
    token_tmdb: Option<String>,
    sluzba_overena: Option<Result<(), String>>,
    /// H476: účty na sťahovanie, ich úložisko, overovaný účet (kam uložiť) a účet, ktorému sa mení meno
    ucty: crate::ucty_stahovania::UctyStahovania,
    ulozisko_uctov: crate::ucty_stahovania::UloziskoUctov,
    overovany_stahovania: Option<Option<usize>>,
    ucet_v_uprave: Option<usize>,
    /// H476b: spracované výbery z Večernice a odmietnuté súbory, ktoré už boli ohlásené
    vecernica: crate::na_stiahnutie::Spracovane,
    /// stopy, ktoré sa na stanici vynechávajú vždy
    vynechane: crate::vynechane::Vynechane,
    vecernica_hlasene: std::collections::HashSet<String>,
    /// čo sa stalo s reláciami z Večernice (súbor `stav-relacii.json`) a kedy sa naposledy pozrel priečinok a stav
    stav_vecernice: crate::stav_relacii::StavRelacii,
    vecernica_kedy: Option<std::time::Instant>,
    /// moje TV stanice spoločné s Večernicou
    moje_stanice: crate::moje_stanice::MojeStanice,
    sledovac: crate::sledovac::Sledovac,
    /// stiahnuté, pozreté a „chcem vidieť“ spoločné s Večernicou a jej odporúčania
    tituly_stav: crate::tituly::Tituly,
    /// kde človek prestal pozerať a kedy sa pri ktorej položke naposledy menil spoločný stav
    miesta: Miesta,
    historia: Miesta,
    stav_miesta: Option<(String, i64)>,
    odporucane: crate::odporucane::Odporucane,
    /// synchronizácia s inými počítačmi; čo je na webe z našich záznamov a kedy sa človek naposledy vrátil do okna
    vymena: crate::vymena::Vymena,
    web_nacitany: bool,
    kol_po_pripojeni: u8,
    na_webe: Option<(u64, Option<crate::moje_stanice::Zoznam>)>,
    okno_kedy: std::time::Instant,
    /// tituly servera Kinovna a porovnanie s TV programom
    kinovna: crate::kinovna::Kinovna,
    karty: crate::karty::Karty,
    stiahnute: crate::stiahnute::Stiahnute,
    /// úlohy radu, ktoré už v zozname Stiahnuté sú
    stiahnute_ulohy: std::collections::HashSet<u64>,
    stiahnute_prehladane: bool,
    v_kinovni: crate::kinovna::Hladac,
    /// karta Kinovne pre nové rozhranie
    karta_kinovny: kinovna::KartaKinovny,
    /// hudba v počítači a karta LÝRA
    hudba: crate::hudba::Hudba,
    karta_lyry: lyra::KartaLyry,
    stav_vecernice_kedy: Option<std::time::Instant>,
    /// hlásenie nad obrazovkou (zmizne pri ďalšom klávese)
    hlasenie: Option<String>,
    /// hlásenie v paneli čísla Živej TV
    hlasenie_stanice: bool,
    ziadost: Option<ZiadostOkna>,
    poslane_obrazky: Vec<ZiadostObrazka>,
    pokoj: Option<u32>,
    minuta: i64,
    /// mierka posledného kreslenia (šírka obrázkov)
    mierka: f32,
    obraz: Vec<u32>,
    rozmer: (usize, usize),
    /// posun plochy v okne a mierka (myš)
    plocha_v_okne: (f32, f32, f32),
    zmena: bool,
    /// H486: okno PC (klasická aplikácia Windows ovládaná myšou) – `None` = obrazovky TV (skúšky, krabička)
    pc: Option<Box<pc::Pc>>,
}

impl std::fmt::Debug for Riadenie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Riadenie")
    }
}

fn vzhlad() -> Vzhlad<'static> {
    Vzhlad { tema: orchidea_vzhlad::tema::TEMY[0], pozadie: PozadieDomova::Farebne, jazyk: Jazyk::Sk }
}

/// Pole zadania voľby nastavení (texty z katalógu `stiahnutie.*`).
fn pole_volby(v: Volba) -> Pole {
    let (nadpis, navod, klavesnica) = match v {
        Volba::Priecinok => {
            ("stiahnutie.nastavenie.priecinok", "stiahnutie.nastavenie.priecinok_navod", DruhKlavesnice::Text)
        }
        Volba::Predstih => {
            ("stiahnutie.nastavenie.predstih", "stiahnutie.nastavenie.minuty_navod", DruhKlavesnice::Adresa)
        }
        Volba::Presah => {
            ("stiahnutie.nastavenie.presah", "stiahnutie.nastavenie.minuty_navod", DruhKlavesnice::Adresa)
        }
        Volba::KapitolyMin => {
            ("stiahnutie.nastavenie.kapitoly", "stiahnutie.nastavenie.kapitoly_navod", DruhKlavesnice::Adresa)
        }
        Volba::SluzbaAdresa => (
            "stiahnutie.nastavenie.sluzba_adresa",
            "stiahnutie.nastavenie.sluzba_adresa_navod",
            DruhKlavesnice::Adresa,
        ),
        Volba::SluzbaToken => {
            ("stiahnutie.nastavenie.sluzba_token", "stiahnutie.nastavenie.token_navod", DruhKlavesnice::Text)
        }
        Volba::TmdbToken => {
            ("stiahnutie.nastavenie.tmdb_token", "stiahnutie.nastavenie.token_navod", DruhKlavesnice::Text)
        }
        Volba::MenoUctu => {
            ("stiahnutie.nastavenie.meno_uctu", "stiahnutie.nastavenie.meno_uctu_navod", DruhKlavesnice::Text)
        }
        Volba::NaStiahnutie => (
            "stiahnutie.nastavenie.na_stiahnutie",
            "stiahnutie.nastavenie.priecinok_navod",
            DruhKlavesnice::Text,
        ),
        _ => ("stiahnutie.nastavenie.jazyky", "stiahnutie.nastavenie.jazyky_navod", DruhKlavesnice::Text),
    };
    let token = matches!(v, Volba::SluzbaToken | Volba::TmdbToken);
    Pole {
        nadpis,
        navod: Some(navod),
        napoveda: None,
        klavesnica,
        // token sa pri písaní neukazuje (ako heslo); prázdny = zmazať
        skryte: token,
        povinne: !token && v != Volba::SluzbaAdresa,
        udaje: true,
        potvrdit: "stiahnutie.nastavenie.ulozit",
        spat: "s3.spat_zrusit",
    }
}

/// Pridanie zdroja so zameraným Xtream Codes (účet aplikácie je Xtream).
fn pridanie(st: StupnicaTv) -> PridanieZdroja {
    let mut p = PridanieZdroja::nova(st);
    for k in [Kluc::Dole, Kluc::Vpravo] {
        if matches!(p.stav(), StavZdroja::Druh { zamerany: DruhZdroja::Xtream }) {
            break;
        }
        let mut skusobna = p.clone();
        skusobna.udalost(UdalostZdroja::Kluc(k));
        if matches!(skusobna.stav(), StavZdroja::Druh { zamerany: DruhZdroja::Xtream }) {
            p = skusobna;
        }
    }
    p
}

impl Riadenie {
    /// Nové riadenie: s účtom overí účet a načíta stanice (obrazovka Načítavam), bez neho pridanie zdroja.
    /// Rozpracované sťahovania z minula sa pridajú do radu ako pozastavené.
    pub fn nova(p: Prostredie, zobud: Zobud) -> Riadenie {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(0, 0, VelkostPisma::Bezne));
        let pamat = p.priecinok.join("pamat");
        let pracovnik = Pracovnik::spusti(p.ucet.as_ref(), &pamat, p.hodiny, zobud.clone());
        let rad = Rad::spusti(&p.priecinok, p.stahovac, p.hodiny, p.pasmo_min, zobud.clone());
        let mut nastavenia = Nastavenia::nacitaj(&p.priecinok);
        if p.testovaci {
            // Videá ani priečinok spoločný s Večernicou sa nepoužijú
            nastavenia.priecinok = p.priecinok.join("videa");
            nastavenia.na_stiahnutie = p.priecinok.join("na-stiahnutie");
        }
        rad.nastav_prebalenie(&nastavenia.jazyky, nastavenia.kapitoly, nastavenia.kapitoly_min);
        rad.nastav_tempo(nastavenia.tempo);
        // prvé spustenie: priečinok sťahovania (Videá\ORCHIDEA) a nastavenia si ORCHIDEA vytvorí sama
        if !p.priecinok.join(crate::nastavenia::SUBOR).exists() {
            let _ = nastavenia.uloz(&p.priecinok);
        }
        let _ = std::fs::create_dir_all(&nastavenia.priecinok);
        // H476b: priečinok výberov z Večernice (Videá\ORCHIDEA\Na stiahnutie) – ORCHIDEA z neho len číta
        let _ = std::fs::create_dir_all(&nastavenia.na_stiahnutie);
        let sledovac = crate::sledovac::Sledovac::spusti(&nastavenia.na_stiahnutie, zobud.clone());
        let kinovna =
            crate::kinovna::Kinovna::spusti(&p.priecinok, p.tajne, nastavenia.kinovna(), zobud.clone());
        let (ucty, chybnych_uctov) = crate::ucty_stahovania::UctyStahovania::nacitaj(&p.priecinok, &p.ucty);
        let stopy = tvprogram::nacitaj_stopy(&p.priecinok);
        let navrh = rozpracovane::nacitaj_zo(&p.priecinok, SUBOR_NAVRHU)
            .into_iter()
            .map(|z| {
                let s = stopy.iter().find(|x| x.0 == z.kluc()).map(|x| {
                    x.1.iter()
                        .map(|&(id, o)| udaje::VyberStopy {
                            id,
                            popis: String::new(),
                            jazyk: None,
                            oznacena: o,
                        })
                        .collect()
                });
                udaje::PolozkaNavrhu { nazov: z.nazov(), zaznam: z, stopy: s }
            })
            .collect();
        let tituly_stav = crate::tituly::Tituly::nacitaj(&pamat, (p.hodiny)());
        let token_sluzby = (p.tajne.nacitaj)(&p.priecinok, crate::tajne::TOKEN_SLUZBY);
        let token_tmdb = (p.tajne.nacitaj)(&p.priecinok, crate::tajne::TOKEN_TMDB);
        rad.nastav_kniznicu(nastavenia.nazvoslovie, token_tmdb.clone());
        let karty = crate::karty::Karty::nove(
            &pamat,
            token_tmdb.clone(),
            p.hodiny,
            std::sync::Arc::new(crate::tmdb::prenos_siete),
            zobud.clone(),
        );
        let obrazovka = match &p.ucet {
            Some(u) => {
                pracovnik.poziadaj(Poziadavka::Over(u.clone()));
                Obrazovka::Uvod
            }
            None => Obrazovka::Pridanie(Box::new(pridanie(st)), false),
        };
        let menovka = p.ucet.as_ref().map(|u| udaje::menovka(&u.server)).unwrap_or_default();
        let spolocna = if p.testovaci { crate::poverenie::TESTOVACIA } else { crate::poverenie::WINDOWS };
        let mut r = Riadenie {
            testovaci: p.testovaci,
            st,
            obrazovka,
            spat: Vec::new(),
            pracovnik,
            rad,
            ucet: p.ucet,
            overovany: false,
            oblubene: Oblubene::nacitaj(&p.priecinok),
            navrh,
            oznacene: tvprogram::nacitaj_oznacene(&p.priecinok),
            zhliadnutie: zhliadnutie::nacitaj(&p.priecinok),
            nastavenia_tv: tvprogram::nacitaj_nastavenia_tv(&p.priecinok),
            program_tv: std::collections::HashMap::new(),
            program_sluzby: std::collections::HashMap::new(),
            program_vecernice: crate::program_vecernice::ProgramVecernice::default(),
            verejne_stranky: crate::verejny_program::VerejnyProgram::spusti(
                &pamat,
                p.pasmo_min,
                p.verejne,
                zobud.clone(),
            ),
            program_verejny: crate::program_vecernice::ProgramVecernice::default(),
            stranky_cakaju: (0, false),
            zobud: zobud.clone(),
            program_tv_znova: std::collections::HashMap::new(),
            spojenie: spojenie::Spojenie::default(),
            historia_zadana: 0,
            katalog_stanic: None,
            katalog_vyziadany: false,
            katalog_prisiel: false,
            trvale: Vec::new(),
            z_tv_programu: std::collections::HashSet::new(),
            sondy: std::collections::HashMap::new(),
            chyby_sond: std::collections::HashMap::new(),
            sonda_zadana: None,
            tajne: p.tajne,
            token_sluzby,
            token_tmdb,
            sluzba_overena: None,
            ucty,
            ulozisko_uctov: p.ucty,
            overovany_stahovania: None,
            ucet_v_uprave: None,
            vecernica: crate::na_stiahnutie::Spracovane::nacitaj(&pamat),
            vynechane: crate::vynechane::Vynechane::nacitaj(&pamat),
            vecernica_hlasene: std::collections::HashSet::new(),
            stav_vecernice: crate::stav_relacii::StavRelacii::nacitaj(&pamat),
            vecernica_kedy: None,
            moje_stanice: crate::moje_stanice::MojeStanice::nacitaj(&pamat),
            sledovac,
            vymena: crate::vymena::Vymena::nacitaj(
                &p.priecinok,
                p.tajne,
                tituly_stav.zariadenie(),
                crate::vymena::web,
                spolocna,
            ),
            web_nacitany: false,
            kol_po_pripojeni: 0,
            na_webe: None,
            okno_kedy: std::time::Instant::now(),
            tituly_stav,
            miesta: Miesta::nacitaj(&pamat, crate::miesta::MIESTA),
            historia: Miesta::nacitaj(&pamat, crate::miesta::HISTORIA),
            stav_miesta: None,
            odporucane: crate::odporucane::Odporucane::default(),
            stiahnute: crate::stiahnute::Stiahnute::nove(&p.priecinok, zobud.clone()),
            stiahnute_ulohy: std::collections::HashSet::new(),
            stiahnute_prehladane: false,
            kinovna,
            karty,
            v_kinovni: crate::kinovna::Hladac::default(),
            karta_kinovny: kinovna::KartaKinovny::default(),
            hudba: crate::hudba::Hudba::nova(&pamat, nastavenia.hudba.clone(), zobud.clone()),
            karta_lyry: lyra::KartaLyry::nova(&p.priecinok, zobud.clone()),
            stav_vecernice_kedy: None,
            priecinok: p.priecinok,
            nastavenia,
            hodiny: p.hodiny,
            pasmo_min: p.pasmo_min,
            posun_servera_min: 0,
            adresa_stanic: std::sync::Arc::default(),
            uloz_ucet: p.uloz_ucet,
            vyber_priecinka: p.vyber_priecinka,
            menovka,
            stanice: Vec::new(),
            tituly: BTreeMap::new(),
            vod_udaje: None,
            vod_caka: false,
            filmy: filmy::Filmy::default(),
            prave_bezi: prave_bezi::PraveBezi::default(),
            cakajuci_detail: None,
            detail: None,
            archiv: None,
            hlasenie: None,
            hlasenie_stanice: false,
            ziadost: None,
            poslane_obrazky: Vec::new(),
            pokoj: None,
            minuta: 0,
            mierka: 2.0 / 3.0,
            obraz: Vec::new(),
            rozmer: (0, 0),
            plocha_v_okne: (0.0, 0.0, 1.0),
            zmena: true,
            pc: None,
        };
        r.nastav_ucty_radu();
        r.nacitaj_rozpracovane();
        if chybnych_uctov > 0 {
            r.hlas(format!(
                "{chybnych_uctov} účtov na sťahovanie sa nedalo načítať – zadaj ich znova v Nastaveniach."
            ));
        }
        r
    }

    /// Rozpracované sťahovania z minula → rad (pozastavené, na pokračovanie).
    fn nacitaj_rozpracovane(&mut self) {
        let Some(u) = &self.ucet else { return };
        let p = u.prihlasenie();
        for z in rozpracovane::nacitaj(&self.priecinok) {
            if let Ok(plan) = z.plan(&p) {
                let nazov = z.nazov();
                self.rad.pridaj(&nazov, plan, z, true);
            }
        }
    }

    // ------------------------------------------------------------------------------------ stav pre okno

    /// Píše sa text (Backspace maže, písmená idú do poľa)?
    pub fn pise(&self) -> bool {
        match &self.obrazovka {
            Obrazovka::Pridanie(z, _) | Obrazovka::PridanieStahovania(z, _) => z.zadanie().is_some(),
            Obrazovka::Ziva(z) => z.pise_text(),
            Obrazovka::Zadanie(..) => true,
            _ => false,
        }
    }

    /// Jednorazový časovač pokoja ľavého menu (ms) – okno ho nastaví a po ňom zavolá [`Self::pokoj`].
    pub fn pokoj_ms(&self) -> Option<u32> {
        self.pokoj
    }

    /// Žiadosť na okno (Prieskumník, výber priečinka).
    pub fn vezmi_ziadost(&mut self) -> Option<ZiadostOkna> {
        self.ziadost.take()
    }

    /// Sťahuje sa niečo? S `aj_caka` sa ráta aj to, čo v rade len čaká.
    pub fn stahuje(&self, aj_caka: bool) -> bool {
        let ano = |s: &StavUlohy| *s == StavUlohy::Bezi || aj_caka && *s == StavUlohy::Caka;
        self.rad.snimka().iter().any(|u| ano(&u.stav))
    }

    /// Titulok okna (pri sťahovaní s percentami).
    pub fn titulok(&self) -> String {
        let bezi = self.rad.snimka().into_iter().find(|u| u.stav == StavUlohy::Bezi);
        match bezi.and_then(|u| u.pokrok.podiel()) {
            Some(p) => format!("ORCHIDEA · sťahujem {} %", (p * 100.0).floor() as u32),
            None => "ORCHIDEA".to_string(),
        }
    }

    /// Treba prekresliť?
    pub fn zmena(&self) -> bool {
        self.zmena
    }

    /// Zatvorenie okna – sťahovanie sa zastaví (stav ostane na pokračovanie).
    pub fn pri_zatvoreni(&mut self) {
        self.rad.zastav_a_cakaj(std::time::Duration::from_secs(3));
        // miesto v práve zatvorenom filme sa ešte pošle serveru
        self.kinovna.ukonci(std::time::Duration::from_millis(1500));
        self.stiahnute.zrus();
        self.hudba.ukonci(std::time::Duration::from_secs(1));
        let teraz = self.teraz();
        // čo sa pošle na server, musí byť skôr na disku
        self.obnov_tituly();
        self.vymena.zatvor(teraz, std::time::Duration::from_secs(3));
    }

    /// Rad sťahovaní (skúšky).
    pub fn rad(&self) -> &Rad {
        &self.rad
    }

    /// Pracovník je bez práce (skúšky).
    pub fn pracovnik_necinny(&self) -> bool {
        self.pracovnik.necinny()
    }

    /// Hlásenie nad obrazovkou (skúšky).
    pub fn hlasenie(&self) -> Option<&str> {
        self.hlasenie.as_deref()
    }

    /// Sekcia, v ktorej je okno.
    pub fn sekcia(&self) -> Sekcia {
        match &self.obrazovka {
            Obrazovka::Stahovanie(s) => match s.zalozka() {
                ZalozkaStahovania::Navrh => Sekcia::NavrhKStiahnutiu,
                ZalozkaStahovania::Stahovanie => Sekcia::Stahovanie,
                ZalozkaStahovania::Nastavenia => Sekcia::Nastavenia,
            },
            Obrazovka::Zadanie(..)
            | Obrazovka::VolbyTv(_)
            | Obrazovka::Ucty(..)
            | Obrazovka::Odstranit(..)
            | Obrazovka::PridanieStahovania(..) => Sekcia::Nastavenia,
            Obrazovka::Stopy(..) => Sekcia::NavrhKStiahnutiu,
            Obrazovka::TvProgram(_) => Sekcia::TvProgram,
            _ => Sekcia::Iptv,
        }
    }

    /// Návrh k stiahnutiu (skúšky).
    pub fn navrh(&self) -> &[udaje::PolozkaNavrhu] {
        &self.navrh
    }

    /// Meno obrazovky (skúšky).
    pub fn meno_obrazovky(&self) -> &'static str {
        match &self.obrazovka {
            Obrazovka::Uvod => "uvod",
            Obrazovka::Pridanie(..) => "pridanie",
            Obrazovka::Chyba(_) => "chyba",
            Obrazovka::Ziva(_) => "ziva",
            Obrazovka::Detail(_) => "detail",
            Obrazovka::Archiv(..) => "archiv",
            Obrazovka::Stahovanie(_) => "stahovanie",
            Obrazovka::Zadanie(..) => "zadanie",
            Obrazovka::TvProgram(_) => "tvprogram",
            Obrazovka::Stopy(..) => "stopy",
            Obrazovka::VolbyTv(_) => "volby_tv",
            Obrazovka::Ucty(_, None) => "ucty",
            Obrazovka::Ucty(_, Some(_)) => "ucet",
            Obrazovka::Odstranit(..) => "odstranit",
            Obrazovka::PridanieStahovania(..) => "pridanie_stahovania",
        }
    }

    /// Živá TV (aj pod inou obrazovkou) – skúšky.
    pub fn ziva(&self) -> Option<&ZivaTv> {
        std::iter::once(&self.obrazovka).chain(self.spat.iter()).find_map(|o| match o {
            Obrazovka::Ziva(z) => Some(&**z),
            _ => None,
        })
    }

    /// Detail (skúšky).
    pub fn detail_vod(&self) -> Option<&DetailVod> {
        match &self.obrazovka {
            Obrazovka::Detail(d) => Some(d),
            _ => None,
        }
    }

    /// Archív (skúšky).
    pub fn archiv_stanice(&self) -> Option<&ArchivStanice> {
        match &self.obrazovka {
            Obrazovka::Archiv(a, _) => Some(a),
            _ => None,
        }
    }

    /// Obrazovka Sťahovanie (skúšky).
    pub fn stahovanie(&self) -> Option<&ObrazovkaStahovania> {
        match &self.obrazovka {
            Obrazovka::Stahovanie(s) => Some(s),
            _ => None,
        }
    }

    /// TV program (skúšky).
    pub fn tv_program(&self) -> Option<&orchidea_tv::tvprogram::ObrazovkaTvProgramu> {
        match &self.obrazovka {
            Obrazovka::TvProgram(t) => Some(t),
            _ => None,
        }
    }

    /// Výber stôp (skúšky).
    pub fn stopy(&self) -> Option<&orchidea_tv::tvprogram::ObrazovkaStop> {
        match &self.obrazovka {
            Obrazovka::Stopy(s, _) => Some(s),
            _ => None,
        }
    }

    /// Označené relácie TV programu (skúšky).
    pub fn oznacene(&self) -> &orchidea_tvprogram::Oznacene {
        &self.oznacene
    }

    /// Nastavenia TV programu (skúšky).
    pub fn nastavenia_tv(&self) -> &orchidea_tvprogram::NastaveniaTvProgramu {
        &self.nastavenia_tv
    }

    /// Trvalé označenie staníc služby (skúšky).
    pub fn trvale_stanice(&self) -> &[(String, String)] {
        &self.trvale
    }

    fn ziva_mut(&mut self) -> Option<&mut ZivaTv> {
        std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()).find_map(|o| match o {
            Obrazovka::Ziva(z) => Some(&mut **z),
            _ => None,
        })
    }

    fn hlas(&mut self, t: impl Into<String>) {
        self.hlasenie = Some(t.into());
        self.zmena = true;
    }

    fn teraz(&self) -> i64 {
        (self.hodiny)()
    }

    /// Čas pre Živú TV (teraz/ďalej) – pri zmene minúty, bez časovača.
    fn cas(&mut self) {
        let teraz = self.teraz();
        if teraz / 60 == self.minuta {
            return;
        }
        self.minuta = teraz / 60;
        let posun_s = self.pasmo_min * 60;
        if let Some(z) = self.ziva_mut()
            && z.udalost(UdalostStanic::Cas { teraz, posun_s }).prekresli.is_some()
        {
            self.zmena = true;
        }
        // H473: TV program (čas teraz) a označené relácie, ktoré medzitým skončili → návrh
        if let Some(t) = self.tv_mut()
            && t.nastav_cas(teraz)
        {
            self.zmena = true;
        }
        self.synchronizuj_navrh();
        self.dopln_historiu(teraz);
    }

    // -------------------------------------------------------------------------------- odpovede

    /// Spracuje odpovede pracovníka a zmeny radu (po zobudení okna); `true` = prekresliť.
    pub fn spracuj(&mut self) -> bool {
        self.skus_pripojit();
        while let Ok(o) = self.pracovnik.odpovede.try_recv() {
            self.odpoved(o);
        }
        // H476: sondy stôp účtami na sťahovanie (rad)
        for (k, r) in self.rad.vezmi_sondy() {
            self.zmena = true;
            self.sonda_prisla(k, r);
        }
        self.obnov_stahovanie();
        if self.pc.is_some() {
            // H486: okno PC – priebeh sťahovania (tabuľka, stavový riadok) len pri zmene
            self.pc_zmena_radu();
        }
        self.cas();
        self.dopln_sondy();
        self.sleduj_vecernicu();
        if self.program_vecernice.prevezmi() {
            self.dopln_program_tv();
        }
        if self.program_verejny.prevezmi() {
            self.zmena = true;
        }
        let v = (self.verejne_stranky.cakaju().len(), self.verejne_stranky.nejde());
        if v != self.stranky_cakaju {
            self.stranky_cakaju = v;
            self.zmena = true;
        }
        self.zmena |= self.kinovna.vezmi_zmenu();
        if let Some(t) = self.kinovna.vezmi_oznam() {
            self.hlas(t);
        }
        self.zmena |= self.zmena_lyry();
        self.zmena |= self.karty.vezmi_zmenu();
        self.dopln_stiahnute();
        self.zmena |= self.stiahnute.vezmi_zmenu();
        self.zmena
    }

    fn obnov_stahovanie(&mut self) {
        if !matches!(self.obrazovka, Obrazovka::Stahovanie(_)) {
            return;
        }
        let stav = self.stav_nastaveni();
        let cakajuce = self.cakajuce().0;
        if let Obrazovka::Stahovanie(s) = &mut self.obrazovka {
            let u =
                udaje::udaje_stahovania(&self.navrh, &cakajuce, &self.rad.snimka(), &self.nastavenia, &stav);
            if &u != s.udaje() {
                s.vymen_udaje(u);
                self.zmena = true;
            }
        }
    }

    fn odpoved(&mut self, o: Odpoved) {
        self.zmena = true;
        match o {
            Odpoved::Overenie(u, r) => self.overenie(u, r),
            Odpoved::Stanice(Ok((kat, stanice))) => {
                let u = udaje::udaje_stanic(&self.menovka, &kat, &stanice, &self.oblubene);
                self.stanice = stanice;
                if let Some(k) = self.katalog_stanic.take() {
                    // nový zoznam, trvalé označenia treba nájsť znova
                    self.katalog_stanic_prisiel(Some(k));
                }
                // H476: podklad na prevod rozpracovaných; H476b: výbery z Večernice (stanice sú známe)
                self.dopln_podklady();
                self.skontroluj_vecernicu();
                self.vyslo_spojenie();
                if let Some(p) = self.pc.as_deref_mut() {
                    // H486: okno PC má vlastné zoznamy (obrazovka TV sa nevytvára)
                    p.stanice_prisli(kat);
                    self.minuta = 0;
                    self.ziadaj_kategorie_vod();
                    self.cas();
                    return;
                }
                match self.ziva_mut() {
                    Some(z) => z.vymen_udaje(u),
                    None => {
                        self.spat.clear();
                        self.obrazovka = Obrazovka::Ziva(Box::new(ZivaTv::so_stahovanim(self.st, u)));
                        self.minuta = 0;
                        self.cas();
                    }
                }
                self.ziadosti();
            }
            Odpoved::Stanice(Err(e)) => {
                if self.ziva().is_none() && (self.pc.is_none() || self.stanice.is_empty()) {
                    let druh = match e {
                        Chyba::Prihlasenie(_) => DruhChybyIptv::Prihlasenie,
                        Chyba::Siet(_) | Chyba::Adresa(_) | Chyba::Stav(_) => DruhChybyIptv::Siet,
                        _ => DruhChybyIptv::Zoznam,
                    };
                    self.obrazovka =
                        Obrazovka::Chyba(Box::new(ChybaIptv::nova(self.st, druh, &self.menovka)));
                }
                if matches!(e, Chyba::Prihlasenie(_)) {
                    self.hlas(crate::rozhranie::text_chyby(&e));
                } else {
                    self.nevyslo_spojenie(&e);
                }
            }
            Odpoved::KategorieVod(r) => {
                self.vod_caka = false;
                match r {
                    Ok((f, s)) => {
                        let u = udaje::udaje_vod(&self.menovka, &f, &s);
                        self.vod_udaje = Some(u.clone());
                        if let Some(z) = self.ziva_mut() {
                            z.nastav_vod_udaje(u);
                        }
                        self.ziadosti();
                    }
                    Err(e) => {
                        let t = crate::rozhranie::text_chyby(&e);
                        // nové rozhranie chybu ukáže na stránke Filmy a Seriály, po štarte neruší
                        if self.pc.is_none() {
                            self.hlas(t.clone());
                        }
                        self.filmy.kategorie_neprisli(t);
                    }
                }
            }
            Odpoved::Polozky { druh, kategoria, vysledok } if self.filmy.caka_zoznam(druh, &kategoria) => {
                for t in vysledok.iter().flatten() {
                    self.tituly.insert((druh, t.id()), t.clone());
                }
                self.filmy.zoznam_prisiel(druh, kategoria, vysledok);
            }
            Odpoved::Polozky { druh, kategoria, vysledok } if self.pc.is_some() => {
                let v = vysledok.unwrap_or_else(|e| {
                    self.hlas(crate::rozhranie::text_chyby(&e));
                    Vec::new()
                });
                let ids = self.polozky(druh, v).iter().map(|p| p.id).collect();
                if let Some(p) = self.pc.as_deref_mut() {
                    p.polozky_prisli(druh, kategoria, ids);
                }
            }
            Odpoved::Vysledky(druh, v) if self.pc.is_some() => {
                let ids = self.polozky(druh, v).iter().map(|p| p.id).collect();
                if let Some(p) = self.pc.as_deref_mut() {
                    p.vysledky_prisli(druh, ids);
                }
            }
            Odpoved::Program(i, td) if self.pc.is_some() => {
                if let Some(p) = self.pc.as_deref_mut() {
                    p.program_prisiel(i, *td);
                }
            }
            Odpoved::ObrazokNaDisku => {}
            Odpoved::PraveBezi(id, v) => {
                let teraz = self.teraz();
                self.prave_bezi.prisiel(id, &v, teraz);
            }
            Odpoved::Obrazok(k, o) if self.pc.is_some() => {
                if let Some(p) = self.pc.as_deref_mut() {
                    p.obrazok_prisiel(k, o);
                }
            }
            Odpoved::Polozky { druh, kategoria, vysledok } => {
                let ziadost = ZiadostVod { druh, kategoria };
                let u = match vysledok {
                    Ok(v) => UdalostVod::Polozky { ziadost, polozky: self.polozky(druh, v) },
                    Err(_) => UdalostVod::Chyba(ziadost),
                };
                if let Some(z) = self.ziva_mut() {
                    z.vod_udalost(u);
                }
                self.ziadosti();
            }
            Odpoved::Vysledky(druh, v) => {
                let p = self.polozky(druh, v);
                if let Some(z) = self.ziva_mut() {
                    z.vod_udalost(UdalostVod::Vysledky(druh, p));
                }
                self.ziadosti();
            }
            Odpoved::Detail(druh, id, r) if self.filmy.caka_detail(druh, id) => {
                self.filmy.detail_prisiel(druh, id, r);
            }
            Odpoved::Detail(druh, id, r) => self.detail_prisiel(druh, id, r),
            Odpoved::Sluzba(r) => {
                match &r {
                    Ok(()) => self.hlas("Služba sledovania: token platí."),
                    Err(e) => self.hlas(format!("Služba sledovania: {e}")),
                }
                self.sluzba_overena = Some(r);
                self.obnov_stahovanie();
            }
            Odpoved::Program(i, td) => {
                let (t, d) = *td;
                let (teraz, dalej) =
                    (t.as_ref().map(udaje::relacia_zoznamu), d.as_ref().map(udaje::relacia_zoznamu));
                if let Some(z) = self.ziva_mut() {
                    z.udalost(UdalostStanic::Program { stanica: i, teraz, dalej });
                }
            }
            Odpoved::CelyProgram(i, r) => {
                let program = match r {
                    Ok(p) => p,
                    Err(e) => {
                        self.hlas(crate::rozhranie::text_chyby(&e));
                        Vec::new()
                    }
                };
                self.archiv = Some((i, program));
                self.obnov_archiv();
            }
            Odpoved::ProgramTv(k, v, zo_servera) => {
                if zo_servera {
                    self.program_tv_znova.remove(&k);
                } else {
                    let kedy = self.teraz() + tvprogram::ZNOVA_PO_CHYBE_S;
                    self.program_tv_znova.insert(k.clone(), kedy);
                }
                self.program_tv_prisiel(k, v);
                self.ziadaj_program_tv();
            }
            Odpoved::KatalogStanic(k) => self.katalog_stanic_prisiel(k.map(|k| *k)),
            Odpoved::OpraveneSubory(0) => self.hlas("Všetky súbory sú v poriadku, netreba nič meniť."),
            Odpoved::OpraveneSubory(n) => {
                self.hlas(format!("Opravené súbory: {n}. Zvuk sa v nich už prepína hneď."))
            }
            Odpoved::Sonda(k, r) => self.sonda_prisla(k, r),
            Odpoved::OverenieStahovania(u, r) => self.overenie_stahovania(u, r),
            Odpoved::Obrazok(k, p) => match k {
                KlucObrazka::Logo(i) => {
                    if let Some(z) = self.ziva_mut() {
                        z.udalost(UdalostStanic::Logo(i, p));
                    }
                }
                KlucObrazka::Plagat(d, id) => {
                    if let Some(z) = self.ziva_mut() {
                        z.vod_udalost(UdalostVod::Plagat(d, id, p));
                    }
                }
                KlucObrazka::Detail(d, id) => {
                    if let (Obrazovka::Detail(det), Some((dd, did, _))) = (&mut self.obrazovka, &self.detail)
                        && (*dd, *did) == (d, id)
                    {
                        det.udalost(UdalostDetailuVod::Plagat(p));
                    }
                }
            },
        }
    }

    fn polozky(&mut self, druh: DruhVod, v: Vec<TitulVod>) -> Vec<PolozkaVod> {
        let p = v.iter().map(udaje::polozka_vod).collect();
        for t in v {
            self.tituly.insert((druh, t.id()), t);
        }
        p
    }

    fn overenie(&mut self, u: Ucet, r: Result<crate::katalog::StavUctu, Chyba>) {
        let z_pridania = matches!(self.obrazovka, Obrazovka::Pridanie(..));
        let sam = self.spojenie.overenie(r.is_ok());
        if z_pridania && (sam || !self.overovany) {
            // overenie zrušené (Späť počas overovania) alebo odpoveď pre účet, ktorý človek práve mení
            return;
        }
        self.overovany = false;
        match r {
            Ok(st) => {
                if z_pridania {
                    match (self.uloz_ucet)(&u, &self.priecinok) {
                        Ok(()) => self.hlas("Účet je overený a uložený (zašifrovaný len pre teba)."),
                        Err(e) => self.hlas(format!("Účet je overený, no nepodarilo sa ho uložiť ({e}).")),
                    }
                    // nový účet – zoznamy a obrazovky predošlého preč
                    self.spat.clear();
                    self.vod_udaje = None;
                    self.filmy = filmy::Filmy::default();
                    self.prave_bezi.zabudni();
                    self.tituly.clear();
                    self.obrazovka = Obrazovka::Uvod;
                }
                if st.obsadeny {
                    self.hlas("Účet sa práve používa inde (napríklad na televízore) – sťahovanie môže zlyhať, kým tam prehrávanie beží.");
                }
                self.posun_servera_min = st.posun_servera_min.unwrap_or(0);
                self.adresa_stanic = std::sync::Arc::new(usize::from(st.len_hls).into());
                self.menovka = udaje::menovka(&u.server);
                let prvy = self.ucet.is_none();
                self.ucet = Some(u);
                self.nastav_ucty_radu();
                if prvy {
                    self.nacitaj_rozpracovane();
                }
                self.pracovnik.poziadaj(Poziadavka::Stanice);
            }
            Err(e) if z_pridania => {
                let ch = match e {
                    Chyba::Prihlasenie(_) => ChybaZdroja::Prihlasenie,
                    _ => ChybaZdroja::Adresa,
                };
                if let Obrazovka::Pridanie(z, _) = &mut self.obrazovka {
                    z.udalost(UdalostZdroja::Chyba(ch));
                }
                self.hlas(crate::rozhranie::text_chyby(&e));
            }
            Err(e @ Chyba::Prihlasenie(_)) => {
                // uložený účet server odmietol – zadať znova
                self.obrazovka = Obrazovka::Pridanie(Box::new(pridanie(self.st)), false);
                self.hlas(format!("{} Zadaj účet znova.", crate::rozhranie::text_chyby(&e)));
            }
            Err(e) => {
                // sieť nejde – zoznamy z minula (pamäť) sa dajú prezerať
                self.menovka = udaje::menovka(&u.server);
                self.ucet = Some(u);
                self.nastav_ucty_radu();
                self.nevyslo_spojenie(&e);
                if !sam {
                    self.pracovnik.poziadaj(Poziadavka::Stanice);
                }
            }
        }
    }

    fn detail_prisiel(&mut self, druh: DruhVod, id: u64, r: Result<DetailTitulu, Chyba>) {
        if self.cakajuci_detail != Some((druh, id)) {
            return;
        }
        self.cakajuci_detail = None;
        if self.pc.is_some() {
            return self.pc_detail_prisiel(druh, id, r);
        }
        match r {
            Ok(d) => {
                let mut det = DetailVod::novy(self.st, udaje::udaje_detailu(&d)).so_stiahnutim(true);
                det.nastav_oblubeny(Some(self.oblubene.tituly.contains(&(druh, id))));
                if det.potrebny_plagat()
                    && let (Some(a), Some(w)) = (udaje::plagat_detailu(&d), det.sirka_plagatu())
                {
                    let sirka = (w as f32 * self.mierka).ceil() as usize;
                    let z =
                        ZiadostObrazka { kluc: KlucObrazka::Detail(druh, id), adresa: a.to_string(), sirka };
                    // aj v zozname poslaných – nový zoznam obrázkov Živej TV ho nezahodí, kým je detail otvorený
                    self.poslane_obrazky.push(z.clone());
                    self.pracovnik.pridaj_obrazky(vec![z]);
                }
                self.detail = Some((druh, id, d));
                let stara = std::mem::replace(&mut self.obrazovka, Obrazovka::Detail(Box::new(det)));
                self.spat.push(stara);
            }
            Err(e) => self.hlas(crate::rozhranie::text_chyby(&e)),
        }
    }

    fn obnov_archiv(&mut self) {
        let Obrazovka::Archiv(a, i) = &mut self.obrazovka else { return };
        let Some(s) = self.stanice.get(*i) else { return };
        let program = self.archiv.as_ref().filter(|x| x.0 == *i).map(|x| x.1.as_slice());
        let (rad, navrh) = (&self.rad, &self.navrh);
        let v_rade = |k: &str| rad.obsahuje(k) || navrh.iter().any(|p| p.zaznam.kluc() == k);
        let u = udaje::udaje_archivu(s, program, (self.hodiny)(), self.pasmo_min, &v_rade);
        a.vymen_udaje(u);
        self.zmena = true;
    }

    /// Program, logá, položky a plagáty, ktoré si Živá TV pýta (viditeľné; obrázky nahradia predošlý zoznam).
    fn ziadosti(&mut self) {
        if self.pc.is_some() {
            // H486: okno PC pýta obrázky a program po kreslení (viditeľné karty a riadky)
            return;
        }
        let mierka = self.mierka;
        let px = |b: f32| (b * mierka).ceil().max(1.0) as usize;
        let mut obrazky = Vec::new();
        let mut program = Vec::new();
        let mut polozky = None;
        let stanice = &self.stanice;
        let tituly = &self.tituly;
        let detail_obrazok: Vec<ZiadostObrazka> = self
            .poslane_obrazky
            .iter()
            .filter(|z| matches!(z.kluc, KlucObrazka::Detail(..)))
            .cloned()
            .collect();
        let Some(z) =
            std::iter::once(&mut self.obrazovka).chain(self.spat.iter_mut()).find_map(|o| match o {
                Obrazovka::Ziva(z) => Some(z),
                _ => None,
            })
        else {
            return;
        };
        for i in z.potrebny_program() {
            if let Some(s) = stanice.get(i) {
                program.push((i, s.id));
            }
        }
        z.zabudni_ziadosti_log();
        let (lw, _) = z.rozmer_loga();
        for i in z.potrebne_loga() {
            if let Some(a) = stanice.get(i).and_then(|s| s.logo.clone()) {
                obrazky.push(ZiadostObrazka { kluc: KlucObrazka::Logo(i), adresa: a, sirka: px(lw) });
            }
        }
        // H131 ako na krabičke: náhľad VOD so zameraním v menu – len kategórie (chladne)
        let len_kategorie = z.vod().is_some() && z.menu().v_menu() && !z.polozky_vod_v_menu();
        if !len_kategorie && let Some(k) = z.vod_mut() {
            polozky = k.potrebne_polozky();
            k.zabudni_ziadosti();
            let w = px(k.sirka_karty() as f32);
            for (d, id) in k.potrebne_plagaty() {
                if let Some(a) = tituly.get(&(d, id)).and_then(|t| t.plagat()) {
                    obrazky.push(ZiadostObrazka {
                        kluc: KlucObrazka::Plagat(d, id),
                        adresa: a.to_string(),
                        sirka: w,
                    });
                }
            }
        }
        if !program.is_empty() {
            self.pracovnik.poziadaj(Poziadavka::Program(program));
        }
        if let Some(zi) = polozky {
            let oblubene =
                (zi.kategoria.as_deref() == Some(KATEGORIA_OBLUBENYCH)).then(|| self.oblubene.ids(zi.druh));
            self.pracovnik.poziadaj(Poziadavka::Polozky { druh: zi.druh, kategoria: zi.kategoria, oblubene });
        }
        obrazky.extend(detail_obrazok);
        if obrazky != self.poslane_obrazky {
            self.poslane_obrazky.clone_from(&obrazky);
            self.pracovnik.nastav_obrazky(obrazky);
        }
    }

    // ----------------------------------------------------------------------------------- klávesy

    /// Kláves (ako diaľkový ovládač); `true` = prekresliť.
    pub fn kluc(&mut self, k: Kluc) -> bool {
        self.cas();
        if self.hlasenie.take().is_some() {
            self.zmena = true;
        }
        if self.hlasenie_stanice {
            self.hlasenie_stanice = false;
            if let Some(z) = self.ziva_mut() {
                z.udalost(UdalostStanic::Hlasenie(None));
            }
            self.zmena = true;
        }
        self.pokoj = None;
        // Domov IPTV: späť na Živú TV
        if k == Kluc::Domov && !self.pise() {
            if matches!(
                self.obrazovka,
                Obrazovka::Detail(_)
                    | Obrazovka::Archiv(..)
                    | Obrazovka::Stahovanie(_)
                    | Obrazovka::Zadanie(..)
                    | Obrazovka::TvProgram(_)
                    | Obrazovka::Stopy(..)
                    | Obrazovka::VolbyTv(_)
                    | Obrazovka::Ucty(..)
                    | Obrazovka::Odstranit(..)
                    | Obrazovka::PridanieStahovania(..)
            ) {
                while !matches!(self.obrazovka, Obrazovka::Ziva(_)) && !self.spat.is_empty() {
                    self.spat_obrazovka();
                }
            }
            return self.zmena;
        }
        match &mut self.obrazovka {
            Obrazovka::Uvod => {}
            Obrazovka::Pridanie(z, zmena_uctu) => {
                let zmena_uctu = *zmena_uctu;
                let o = z.udalost(UdalostZdroja::Kluc(k));
                self.zmena |= o.prekresli.is_some();
                match o.prikaz {
                    Some(PrikazZdroja::Uloz(zadany)) => self.uloz_zdroj(zadany),
                    Some(PrikazZdroja::ZrusOverenie) => self.overovany = false,
                    Some(PrikazZdroja::Zavriet) if zmena_uctu => self.spat_obrazovka(),
                    _ => {}
                }
            }
            Obrazovka::Chyba(c) => {
                let o = c.kluc(k);
                self.zmena |= o.prekresli.is_some();
                match o.prikaz {
                    Some(PrikazChybyIptv::SkusitZnova) => {
                        self.obrazovka = Obrazovka::Uvod;
                        match self.ucet.clone() {
                            Some(u) => self.pracovnik.poziadaj(Poziadavka::Over(u)),
                            None => self.obrazovka = Obrazovka::Pridanie(Box::new(pridanie(self.st)), false),
                        }
                    }
                    Some(PrikazChybyIptv::PridatZdroj) => self.zmen_ucet(),
                    _ => {}
                }
            }
            Obrazovka::Ziva(z) => {
                let o = z.udalost(UdalostStanic::Kluc(k));
                self.zmena |= o.prekresli.is_some();
                self.pokoj = if matches!(z.menu().zamerana(), Some(orchidea_tv::iptv::CastIptv::Hladat)) {
                    None
                } else {
                    z.potrebny_pokoj()
                };
                if let Some(p) = o.prikaz {
                    self.prikaz_zivej(p);
                }
                self.ziadosti();
            }
            Obrazovka::Detail(d) => {
                let o = d.udalost(UdalostDetailuVod::Kluc(k));
                self.zmena |= o.prekresli.is_some();
                if let Some(p) = o.prikaz {
                    self.prikaz_detailu(p);
                }
            }
            Obrazovka::Archiv(a, i) => {
                let i = *i;
                let o = a.kluc(k);
                self.zmena |= o.prekresli.is_some();
                match o.prikaz {
                    Some(PrikazArchivu::Stiahni(den, rel)) => self.stiahni_archiv(i, den, rel),
                    Some(PrikazArchivu::Zavriet) => self.spat_obrazovka(),
                    None => {}
                }
            }
            Obrazovka::Stahovanie(s) => {
                let o = s.kluc(k);
                self.zmena |= o.prekresli.is_some();
                match o.prikaz {
                    Some(PrikazStahovania::Akcia(i, a)) => self.akcia_stahovania(i, a),
                    Some(PrikazStahovania::AkciaNavrhu(i, a)) => self.akcia_navrhu(i, a),
                    Some(PrikazStahovania::Nastavenie(i)) => self.nastavenie(i),
                    Some(PrikazStahovania::Zavriet) => self.spat_obrazovka(),
                    None => {}
                }
            }
            Obrazovka::Zadanie(z, v) => {
                let v = *v;
                match z.udalost(UdalostZadania::Kluc(k)) {
                    OdozvaZadania::Nic => {}
                    OdozvaZadania::Prekresli(_) => self.zmena = true,
                    OdozvaZadania::Hotovo(t) => self.uloz_volbu(v, &t),
                    OdozvaZadania::Spat => self.spat_obrazovka(),
                }
            }
            Obrazovka::TvProgram(t) => {
                let o = t.kluc(k);
                self.zmena |= o.prekresli;
                if let Some(p) = o.prikaz {
                    self.prikaz_tv(p);
                }
                self.ziadaj_program_tv();
            }
            Obrazovka::Stopy(s, kluc) => {
                let kluc = kluc.clone();
                let o = s.kluc(k);
                self.zmena |= o.prekresli;
                if let Some(p) = o.prikaz {
                    self.prikaz_stop(p, &kluc);
                }
            }
            Obrazovka::VolbyTv(v) => {
                let (p, prekresli) = v.kluc(k);
                self.zmena |= prekresli;
                if let Some(p) = p {
                    self.prikaz_volieb_tv(p);
                }
            }
            Obrazovka::Ucty(..) | Obrazovka::Odstranit(..) | Obrazovka::PridanieStahovania(..) => {
                self.kluc_uctov(k)
            }
        }
        self.zmena
    }

    /// Uplynul pokoj ľavého menu (okno – jednorazový časovač).
    pub fn pokoj(&mut self) -> bool {
        self.pokoj = None;
        if self.pc.is_some() {
            return self.pc_pokoj();
        }
        if let Obrazovka::Ziva(z) = &mut self.obrazovka {
            let o = z.udalost(UdalostStanic::Pokoj);
            self.zmena |= o.prekresli.is_some();
            if let Some(p) = o.prikaz {
                self.prikaz_zivej(p);
            }
            self.ziadosti();
        }
        self.zmena
    }

    /// Myš: body okna → body plochy; Živá TV ju vie (pohyb = zameranie, klik = OK, koliesko), inde koliesko = šípky.
    pub fn mys(&mut self, m: MysOkna) -> bool {
        let (ox, oy, mi) = self.plocha_v_okne;
        let bod = |x: f32, y: f32| ((x - ox) / mi, (y - oy) / mi);
        let m_tv = match m {
            MysOkna::Pohyb { x, y } => {
                let (x, y) = bod(x, y);
                Mys::Pohyb { x, y }
            }
            MysOkna::Klik { x, y } => {
                let (x, y) = bod(x, y);
                Mys::Stlacenie { x, y }
            }
            MysOkna::Koliesko(n) => Mys::Koliesko { riadky: n },
        };
        if let Obrazovka::Ziva(z) = &mut self.obrazovka {
            let o = z.mys(m_tv);
            self.zmena |= o.prekresli.is_some();
            if let Some(p) = o.prikaz {
                self.prikaz_zivej(p);
            }
            if o.prekresli.is_some() {
                self.ziadosti();
            }
            if let Mys::Stlacenie { x, y } = m_tv {
                // pustenie hneď za stlačením (ťahanie posuvníka okno zatiaľ nerobí)
                z_pustenie(self, x, y);
            }
            return self.zmena;
        }
        // H473: TV program, výber stôp a nastavenia TV programu vedia myš (klik na relácie a stopy)
        match &mut self.obrazovka {
            Obrazovka::TvProgram(t) => {
                let o = t.mys(m_tv);
                self.zmena |= o.prekresli;
                if let Some(p) = o.prikaz {
                    self.prikaz_tv(p);
                }
                self.ziadaj_program_tv();
                return self.zmena;
            }
            Obrazovka::Stopy(s, kluc) => {
                let kluc = kluc.clone();
                let o = s.mys(m_tv);
                self.zmena |= o.prekresli;
                if let Some(p) = o.prikaz {
                    self.prikaz_stop(p, &kluc);
                }
                return self.zmena;
            }
            Obrazovka::VolbyTv(v) => {
                let (p, prekresli) = v.mys(m_tv);
                self.zmena |= prekresli;
                if let Some(p) = p {
                    self.prikaz_volieb_tv(p);
                }
                return self.zmena;
            }
            Obrazovka::Ucty(..) => return self.mys_uctov(m_tv),
            _ => {}
        }
        if let MysOkna::Koliesko(n) = m {
            let k = if n > 0 { Kluc::Dole } else { Kluc::Hore };
            for _ in 0..n.unsigned_abs().min(10) {
                self.kluc(k);
            }
        }
        self.zmena
    }

    fn spat_obrazovka(&mut self) {
        if let Some(o) = self.spat.pop() {
            self.obrazovka = o;
            self.zmena = true;
            if matches!(self.obrazovka, Obrazovka::Ziva(_)) {
                self.detail = None;
                self.poslane_obrazky.retain(|z| !matches!(z.kluc, KlucObrazka::Detail(..)));
                self.ziadosti();
            }
        }
    }

    fn otvor(&mut self, o: Obrazovka) {
        let stara = std::mem::replace(&mut self.obrazovka, o);
        self.spat.push(stara);
        self.zmena = true;
    }

    fn zmen_ucet(&mut self) {
        self.otvor(Obrazovka::Pridanie(Box::new(pridanie(self.st)), true));
    }

    fn uloz_zdroj(&mut self, z: ZadanyZdroj) {
        let ucet = match &z {
            ZadanyZdroj::Xtream { server, meno, heslo, .. } => Ucet::novy(server, meno, heslo).ok(),
            // adresa M3U v tvare Xtream (get.php?username=…&password=…) – účet z nej
            ZadanyZdroj::M3u { adresa, .. } => lyra_iptv::Zdroj::xtream_z_adresy(adresa)
                .and_then(|x| x.prihlasenie())
                .and_then(|p| Ucet::novy(&p.server, &p.meno, &p.heslo).ok()),
        };
        match ucet {
            Some(u) => {
                self.overovany = true;
                self.pracovnik.poziadaj(Poziadavka::Over(u));
            }
            None => {
                let ch = if matches!(z, ZadanyZdroj::M3u { .. }) {
                    ChybaZdroja::Zoznam
                } else {
                    ChybaZdroja::Adresa
                };
                if let Obrazovka::Pridanie(p, _) = &mut self.obrazovka {
                    p.udalost(UdalostZdroja::Chyba(ch));
                }
                if matches!(z, ZadanyZdroj::M3u { .. }) {
                    self.hlas(
                        "Zoznam M3U zatiaľ aplikácia nevie – použi Xtream Codes (server, meno, heslo).",
                    );
                }
            }
        }
    }

    fn prikaz_zivej(&mut self, p: PrikazStanic) {
        match p {
            PrikazStanic::Prehraj(i) => {
                let Some(s) = self.stanice.get(i).cloned() else { return };
                if s.archiv_dni > 0 {
                    let u = udaje::udaje_archivu(&s, None, self.teraz(), self.pasmo_min, &|_| false);
                    self.otvor(Obrazovka::Archiv(Box::new(ArchivStanice::nova(self.st, u)), i));
                    self.pracovnik.poziadaj(Poziadavka::CelyProgram(i, s.id));
                } else {
                    let cislo = s.cislo.unwrap_or(i as u32 + 1);
                    let t =
                        format!("{} – živé vysielanie prehrá až plná aplikácia; stanica nemá archív", s.meno);
                    if let Some(z) = self.ziva_mut() {
                        z.udalost(UdalostStanic::Hlasenie(Some((cislo, t))));
                    }
                    self.hlasenie_stanice = true;
                }
            }
            PrikazStanic::Oblubena(i, ano) => {
                if let Some(s) = self.stanice.get(i) {
                    self.oblubene.stanica(s.id, ano);
                    let _ = self.oblubene.uloz(&self.priecinok);
                }
            }
            PrikazStanic::Hladaj(t) => {
                let slova: Vec<String> =
                    lyra_iptv::bez_diakritiky(&t).split_whitespace().map(str::to_string).collect();
                let v: Vec<usize> = (0..self.stanice.len())
                    .filter(|&i| {
                        let m = lyra_iptv::bez_diakritiky(&self.stanice[i].meno);
                        slova.iter().all(|w| m.contains(w.as_str()))
                    })
                    .collect();
                if let Some(z) = self.ziva_mut() {
                    z.udalost(UdalostStanic::Vysledky(v));
                }
            }
            PrikazStanic::Vod(_) => match self.vod_udaje.clone() {
                Some(u) => {
                    if let Some(z) = self.ziva_mut() {
                        z.nastav_vod_udaje(u);
                    }
                }
                None if !self.vod_caka => {
                    self.vod_caka = true;
                    self.pracovnik.poziadaj(Poziadavka::KategorieVod);
                }
                None => {}
            },
            PrikazStanic::VodDetail(druh, id) => {
                self.cakajuci_detail = Some((druh, id));
                self.pracovnik.poziadaj(Poziadavka::Detail(druh, id));
            }
            PrikazStanic::VodHladaj(druh, t) => self.pracovnik.poziadaj(Poziadavka::Hladaj(druh, t)),
            PrikazStanic::VodOblubeny(druh, id, ano) => {
                self.oblubene.titul(druh, id, ano);
                let _ = self.oblubene.uloz(&self.priecinok);
            }
            PrikazStanic::Navrh => self.otvor_stahovanie(ZalozkaStahovania::Navrh),
            PrikazStanic::TvProgram => self.otvor_tv_program(),
            PrikazStanic::Stahovanie => self.otvor_stahovanie(ZalozkaStahovania::Stahovanie),
            PrikazStanic::Nastavenia | PrikazStanic::Zdroje => {
                self.otvor_stahovanie(ZalozkaStahovania::Nastavenia)
            }
            PrikazStanic::MenuRozbalene(_) | PrikazStanic::Historia | PrikazStanic::Zavriet => {}
        }
    }

    fn otvor_stahovanie(&mut self, z: ZalozkaStahovania) {
        if z == ZalozkaStahovania::Navrh {
            // H476b: nové výbery z Večernice
            self.skontroluj_vecernicu();
        }
        // už otvorená obrazovka Sťahovanie – len iná záložka (nie ďalšia do zásobníka)
        if matches!(self.obrazovka, Obrazovka::Stahovanie(_)) {
            self.spat_obrazovka();
        }
        let cakajuce = self.cakajuce().0;
        let u = udaje::udaje_stahovania(
            &self.navrh,
            &cakajuce,
            &self.rad.snimka(),
            &self.nastavenia,
            &self.stav_nastaveni(),
        );
        self.otvor(Obrazovka::Stahovanie(Box::new(ObrazovkaStahovania::nova(self.st, u, z))));
    }

    fn stav_nastaveni(&self) -> udaje::StavNastaveni {
        udaje::StavNastaveni {
            zdroj: self.menovka.clone(),
            token_sluzby: self.token_sluzby.is_some(),
            sluzba_overena: self.sluzba_overena.clone(),
            token_tmdb: self.token_tmdb.is_some(),
            ucty: self.suhrn_uctov(),
        }
    }

    fn prikaz_detailu(&mut self, p: PrikazDetailuVod) {
        let Some((druh, id, d)) = self.detail.clone() else { return };
        match p {
            PrikazDetailuVod::Zavriet => self.spat_obrazovka(),
            PrikazDetailuVod::Oblubeny(ano) => {
                self.oblubene.titul(druh, id, ano);
                let _ = self.oblubene.uloz(&self.priecinok);
                if let Some(z) = self.ziva_mut() {
                    let v = z.oblubene_vod().to_vec();
                    let mut o = Oblubene { stanice: Vec::new(), tituly: v };
                    o.titul(druh, id, ano);
                    z.nastav_oblubene_vod(o.tituly);
                }
            }
            PrikazDetailuVod::Stiahni(diel) => match (&d, diel) {
                (DetailTitulu::Film(f), _) => {
                    self.zarad_film(&f.film);
                }
                (DetailTitulu::Serial(s), Some(id)) => {
                    if let Some(x) = s.diely.iter().find(|x| x.id == id).cloned() {
                        self.zarad_diel(&s.serial, &x);
                    }
                }
                _ => {}
            },
            PrikazDetailuVod::StiahniSeriu(n) => {
                if let DetailTitulu::Serial(s) = &d {
                    let diely: Vec<_> = s.diely.iter().filter(|x| x.sezona == n).cloned().collect();
                    let mut pridane = 0;
                    for x in &diely {
                        pridane += usize::from(self.zarad_diel_ticho(&s.serial, x));
                    }
                    self.hlas(format!(
                        "Sezóna {n}: do návrhu k stiahnutiu pridaných {pridane} z {} dielov – stiahneš ich v časti Na stiahnutie.",
                        diely.len()
                    ));
                }
            }
            // prehrávanie príde s plnou aplikáciou (detail je bez Prehrať)
            PrikazDetailuVod::Prehraj | PrikazDetailuVod::PrehrajDiel(_) | PrikazDetailuVod::Pokracuj(_) => {}
        }
    }

    /// Film do návrhu k stiahnutiu (detail na TV aj okno PC – H486).
    fn zarad_film(&mut self, f: &lyra_iptv::FilmXtream) -> bool {
        let Some(u) = &self.ucet else { return false };
        let plan = plan_filmu(&u.prihlasenie(), f);
        let zdroj = Zdroj::Film { id: f.id, meno: f.meno.clone(), rok: f.rok, pripona: f.pripona.clone() };
        let nazov = udaje::nazov_filmu(&f.meno, f.rok);
        self.zarad(&nazov, plan, zdroj)
    }

    // ----------------------------------------------------------------------------------- kreslenie

    /// Obraz okna `w` × `h` bodov (0xRRGGBB po riadkoch): obrazovka TV zmenšená na okno a vycentrovaná, okolo
    /// farba okolia; hlásenie dole nad obrazovkou.
    pub fn vykresli(&mut self, w: usize, h: usize) -> &[u32] {
        let (w, h) = (w.max(1), h.max(1));
        let mierka = (w as f32 / PLOCHA.0).min(h as f32 / PLOCHA.1).max(0.05);
        // nová mierka – obrázky v novej šírke až pri ďalších žiadostiach
        self.mierka = mierka;
        let v = vzhlad();
        let k = self.kresli_obrazovku(mierka);
        let p = &k.p;
        let (ox, oy) = (w.saturating_sub(p.sirka) / 2, h.saturating_sub(p.vyska) / 2);
        self.plocha_v_okne = (ox as f32, oy as f32, mierka);
        self.obraz.clear();
        self.obraz.resize(w * h, v.tema.okolie);
        for y in 0..p.vyska.min(h) {
            let z = &p.body[y * p.sirka..y * p.sirka + p.sirka.min(w)];
            let d = (oy + y) * w + ox;
            self.obraz[d..d + z.len()].copy_from_slice(z);
        }
        self.rozmer = (w, h);
        self.zmena = false;
        &self.obraz
    }

    /// Obraz okna – nový len po zmene alebo pri inej veľkosti okna, inak posledný.
    pub fn obraz(&mut self, w: usize, h: usize) -> &[u32] {
        if self.zmena || self.rozmer != (w.max(1), h.max(1)) {
            return self.vykresli(w, h);
        }
        &self.obraz
    }

    /// Snímka aktuálnej obrazovky do PNG (skúška v CI: `--snimka`).
    pub fn uloz_snimku(&mut self, cesta: &Path, mierka: f32) -> std::io::Result<()> {
        self.kresli_obrazovku(mierka).uloz_png(cesta)
    }

    /// Nakreslí aktuálnu obrazovku a hlásenie v mierke `mierka`.
    pub fn kresli_obrazovku(&self, mierka: f32) -> Kreslic {
        let v = vzhlad();
        let mut k = match &self.obrazovka {
            Obrazovka::Uvod => self.kresli_uvod(&v, mierka),
            Obrazovka::Pridanie(z, _) => z.kresli(&v, mierka),
            Obrazovka::Chyba(c) => c.kresli(&v, mierka),
            Obrazovka::Ziva(z) => z.kresli(&v, mierka),
            Obrazovka::Detail(d) => d.kresli(&v, mierka),
            Obrazovka::Archiv(a, _) => a.kresli(&v, mierka),
            Obrazovka::Stahovanie(s) => s.kresli(&v, mierka),
            Obrazovka::Zadanie(z, _) => z.kresli(&v, mierka),
            Obrazovka::TvProgram(t) => t.kresli(&v, mierka),
            Obrazovka::Stopy(s, _) => s.kresli(&v, mierka),
            Obrazovka::VolbyTv(o) | Obrazovka::Ucty(o, _) => o.kresli(&v, mierka),
            Obrazovka::Odstranit(o, _) => o.kresli(&v, mierka),
            Obrazovka::PridanieStahovania(z, _) => z.kresli(&v, mierka),
        };
        if let Some(t) = &self.hlasenie {
            kresli_hlasenie(&mut k, &v, &self.st, t);
        }
        k
    }

    fn kresli_uvod(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st) = (v.tema, &self.st);
        let mut k = Kreslic::novy(PLOCHA.0, PLOCHA.1, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let y = PLOCHA.1 / 2.0;
        k.text_v_strede("ORCHIDEA", 0.0, PLOCHA.0, y, st.titul, t.text);
        let pod = if self.menovka.is_empty() {
            "Načítavam …".to_string()
        } else {
            format!("Načítavam {} …", self.menovka)
        };
        k.text_v_strede(&pod, 0.0, PLOCHA.0, y + st.rozmer(90.0), st.text, t.text_druhy);
        k
    }
}

/// Pustenie tlačidla myši hneď po stlačení (Živá TV čaká pár stlačenie – pustenie).
fn z_pustenie(r: &mut Riadenie, x: f32, y: f32) {
    if let Obrazovka::Ziva(z) = &mut r.obrazovka {
        let o = z.mys(Mys::Pustenie { x, y });
        r.zmena |= o.prekresli.is_some();
    }
}

/// Hlásenie dole na obrazovke (panel s textom, najviac dva riadky).
fn kresli_hlasenie(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, text: &str) {
    let t = v.tema;
    let r = |b: f32| st.rozmer(b);
    let w = (PLOCHA.0 - 2.0 * st.okraj_x()).min(r(1400.0));
    let riadky = prvky_tv::zalom(k, text, w - r(64.0), st.text);
    let n = riadky.len().clamp(1, 3);
    let rh = prvky_tv::rozstup_riadkov(st.text);
    let h = n as f32 * rh + r(48.0);
    let (x, y) = ((PLOCHA.0 - w) / 2.0, PLOCHA.1 - st.okraj_y() - h);
    k.obdlznik(x, y, w, h, 24.0, orchidea_pismo::zmiesaj(t.okolie, t.plocha, 220));
    prvky_tv::panel(k, t, x, y, w, h, None, st.text);
    let mut zy = y + r(24.0) + orchidea_pismo::HORE * st.text.velkost;
    for riadok in riadky.iter().take(n) {
        k.text(riadok, x + r(32.0), zy, st.text, t.text);
        zy += rh;
    }
}
