//! **Okno ORCHIDEA pre Windows ako klasická aplikácia** (H486) – vrstva zobrazenia a vstupu nad tým istým
//! [`Riadenie`] (katalóg Xtream, archív, návrh k stiahnutiu, rad sťahovaní, nastavenia, účty, TV program):
//! vzhľad krabičky (téma Okvetie – Noc, orchideová fialová, plagáty, karty, písmo STONKA), ale rozloženie
//! a ovládanie ako vo Windows – ľavý panel sekcií, horná lišta s poľom Hľadať, obsah, stavový riadok; **myš na
//! prvom mieste** (prejdenie len zvýrazní, klik vyberie alebo stlačí, dvojklik otvorí, pravé tlačidlo = ponuka,
//! koliesko roluje plynule po bodoch, posuvníky sa dajú ťahať, kurzor ruka, bubliny), klávesnica ako doplnok
//! (Tab, šípky, Enter, Esc, Ctrl+F, F5) a polia na písanie ako vo Windows ([`pole`]).
//!
//! Okno Windows (`okno_win`) len podáva správy myši a klávesnice v obrazových bodoch a ukazuje obraz; všetko
//! tu je bez okna a so skúškami na Linuxe. Kreslenie zaregistruje pre každý klikateľný prvok **cieľ** ([`Ciel`])
//! – myš hľadá v cieľoch poslednej snímky, takže čo je nakreslené, to sa dá kliknúť (rovnaká geometria).
//!
//! **Prehrávanie zatiaľ nie** (samostatná úloha – komplexný prehrávač): tlačidlo Prehrať je vypnuté s bublinou.
//! Adresy prúdov s heslom sa nikdy nedávajú do schránky ani iným programom.

mod akcie;
pub mod geometria;
pub(super) mod kreslenie;
pub mod pole;

pub use geometria::Obd;
pub use pole::PoleTextu;

use super::Riadenie;
use crate::pracovnik::{DetailTitulu, KlucObrazka, ZiadostObrazka};
use geometria::{RIADOK, ZAREZ};
use lyra_iptv::{Chyba, KategoriaXtream, Relacia};
use orchidea_tv::iptv::{AkciaStahovania, DruhVod};
use orchidea_tv::s3::Plagat;
use orchidea_vzhlad::ikony::Ikona;
use orchidea_vzhlad::kreslic::Kreslic;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Kľúč kategórie „všetko“, „obľúbené“, „naposledy otvorené“ a „výsledky hľadania na serveri“.
pub const KAT_VSETKO: &str = "*";
pub const KAT_OBLUBENE: &str = orchidea_tv::iptv::KATEGORIA_OBLUBENYCH;
pub const KAT_HISTORIA: &str = "~historia";
pub const KAT_VYSLEDKY: &str = "?vysledky";
/// Súbor naposledy otvorených staníc a titulov (len čísla zo služby).
pub const SUBOR_HISTORIE: &str = "historia-pc.txt";
const NAJVIAC_HISTORIE: usize = 60;
/// plagáty v pamäti (najstaršie preč – na disku ich má pracovník, druhé zobrazenie je bez siete)
const NAJVIAC_PLAGATOV: usize = 200;
/// Bublina sa ukáže po tomto čase nad prvkom (jednorazový časovač okna – nič nebeží naprázdno).
const BUBLINA_MS: u32 = 600;

/// Sekcie v ľavom paneli.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SekciaPc {
    ZivaTv,
    Filmy,
    Serialy,
    Archiv,
    TvProgram,
    Navrh,
    Stahovanie,
    Nastavenia,
}

/// Poradie sekcií v paneli.
pub const SEKCIE: [SekciaPc; 8] = [
    SekciaPc::ZivaTv,
    SekciaPc::Filmy,
    SekciaPc::Serialy,
    SekciaPc::Archiv,
    SekciaPc::TvProgram,
    SekciaPc::Navrh,
    SekciaPc::Stahovanie,
    SekciaPc::Nastavenia,
];

impl SekciaPc {
    pub fn nazov(self) -> &'static str {
        match self {
            SekciaPc::ZivaTv => "Živá TV",
            SekciaPc::Filmy => "Filmy",
            SekciaPc::Serialy => "Seriály",
            SekciaPc::Archiv => "Archív",
            SekciaPc::TvProgram => "TV program",
            SekciaPc::Navrh => "Na stiahnutie",
            SekciaPc::Stahovanie => "Sťahovanie",
            SekciaPc::Nastavenia => "Nastavenia",
        }
    }

    pub fn ikona(self) -> Ikona {
        match self {
            SekciaPc::ZivaTv => Ikona::ZivaTv,
            SekciaPc::Filmy => Ikona::Film,
            SekciaPc::Serialy => Ikona::Serial,
            SekciaPc::Archiv => Ikona::Historia,
            SekciaPc::TvProgram => Ikona::Zoznam,
            SekciaPc::Navrh => Ikona::Zalozka,
            SekciaPc::Stahovanie => Ikona::Ulozit,
            SekciaPc::Nastavenia => Ikona::Nastavenia,
        }
    }

    /// Druh VOD (Filmy, Seriály).
    pub fn druh(self) -> Option<DruhVod> {
        match self {
            SekciaPc::Filmy => Some(DruhVod::Filmy),
            SekciaPc::Serialy => Some(DruhVod::Serialy),
            _ => None,
        }
    }

    /// Sekcia so stĺpcom kategórií.
    pub fn ma_kategorie(self) -> bool {
        matches!(
            self,
            SekciaPc::ZivaTv | SekciaPc::Filmy | SekciaPc::Serialy | SekciaPc::Archiv | SekciaPc::TvProgram
        )
    }
}

/// Čo ukazuje obsah sekcie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pohlad {
    Zoznam,
    /// detail filmu alebo seriálu
    Detail(DruhVod, u64),
    /// archív stanice (index v zozname staníc) – dni a relácie
    Archiv(usize),
}

/// Oblasť s rolovaním.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rol {
    Kategorie,
    Obsah,
    Detail,
    TvStanice,
    TvProgram,
    Formular,
}

/// Tvar kurzora myši.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KurzorPc {
    Sipka,
    Ruka,
    Text,
}

/// Kam idú písmená.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fokus {
    Nic,
    Hladat,
    Formular(usize),
}

/// Čo urobí klik na prvok.
#[derive(Debug, Clone, PartialEq)]
pub enum Akcia {
    Sekcia(SekciaPc),
    /// pole Hľadať a jeho tlačidlo ×
    Hladat,
    VymazHladanie,
    Obnovit,
    Ucet,
    Kategoria(usize),
    /// položka zoznamu sekcie (stanica, titul, riadok návrhu, úloha sťahovania, relácia archívu)
    Polozka(usize),
    Posuvnik(Rol),
    StopaPosuvnika(Rol),
    Spat,
    /// detail: film do návrhu, obľúbený, sezóna, diel (začiarknutie), diel do návrhu, všetky, vybrané, sezóna celá
    StiahnutTitul,
    Oblubeny,
    Sezona(u32),
    Diel(usize),
    StiahnutDiel(usize),
    VybratVsetkyDiely,
    StiahnutVybrane,
    /// Prehrať – vypnuté (prehrávanie príde s komplexným prehrávačom)
    Prehrat,
    /// hviezdička stanice v zozname (index stanice)
    OblubenaStanica(usize),
    /// archív stanice: otvoriť (index stanice), deň, relácia do návrhu
    OtvoritArchiv(usize),
    Den(usize),
    StiahnutRelaciu(usize),
    /// návrh k stiahnutiu
    NavrhVsetko,
    NavrhStiahnut(usize),
    NavrhOdobrat(usize),
    NavrhStopy(usize),
    Stopa(usize, u64),
    CakajucaOdobrat(usize),
    /// sťahovanie: akcia nad vybranou úlohou
    Uloha(AkciaStahovania),
    /// nastavenia (riadok volieb)
    Nastavenie(usize),
    /// kontextová ponuka (položka)
    Ponuka(usize),
    /// formulár / dialóg: pole, tlačidlo (0 = hlavné, 1 = zrušiť, ďalšie), riadok zoznamu
    Pole(usize),
    Tlacidlo(usize),
    Riadok(usize),
    ZavrietHlasenie,
    /// ďalší vzhľad okna (svetlý, tmavý …)
    Vzhlad,
    /// clona pod formulárom – kliky mimo formulára sa nikam nedostanú
    Clona,
    /// relácia archívu stanice (výber; dvojklik = Stiahnuť)
    Relacia(usize),
    /// TV program: televízny deň (posun od dnes), časť dňa (číslo pásu)
    TvDen(i64),
    TvPas(u8),
    /// TV program: relácia (index stanice, začiatok) – odvysielanú stiahne, budúcu označí na stiahnutie
    TvBunka(usize, i64),
}

impl Akcia {
    /// Výber (sekcia, kategória, položka …) sa robí už pri stlačení; tlačidlá až pri pustení nad sebou.
    fn pri_stlaceni(&self) -> bool {
        matches!(
            self,
            Akcia::Sekcia(_)
                | Akcia::Kategoria(_)
                | Akcia::Polozka(_)
                | Akcia::Sezona(_)
                | Akcia::Den(_)
                | Akcia::TvDen(_)
                | Akcia::TvPas(_)
                | Akcia::Riadok(_)
                | Akcia::Relacia(_)
                | Akcia::Clona
        )
    }

    /// Prvok, na ktorý sa dá prejsť klávesom Tab.
    fn tabulatorom(&self) -> bool {
        !matches!(
            self,
            Akcia::Posuvnik(_)
                | Akcia::StopaPosuvnika(_)
                | Akcia::ZavrietHlasenie
                | Akcia::Ponuka(_)
                | Akcia::Clona
                | Akcia::Relacia(_)
        )
    }
}

/// Klikateľný prvok snímky.
#[derive(Debug, Clone, PartialEq)]
pub struct Ciel {
    pub obd: Obd,
    pub akcia: Akcia,
    pub kurzor: KurzorPc,
    pub bublina: Option<String>,
    pub vypnuty: bool,
}

/// Oblasť s rolovaním v snímke (výška alebo šírka obsahu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oblast {
    pub rol: Rol,
    pub obd: Obd,
    pub obsah: f32,
    pub vodorovne: bool,
}

/// Pole na písanie v snímke: hranice znakov (x) na klik myšou.
#[derive(Debug, Clone, PartialEq)]
pub struct PoleNaObrazovke {
    pub fokus: Fokus,
    pub obd: Obd,
    pub hranice: Vec<f32>,
}

/// Mriežka alebo zoznam položiek v snímke (posun výberu klávesmi a jeho zobrazenie).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rozmiestnenie {
    pub stlpcov: usize,
    pub vyska_riadka: f32,
    pub okno: f32,
}

/// Pás TV programu (časť dňa) v snímke: číslo, začiatok a výška v obsahu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PasProgramu {
    pub pas: u8,
    pub od: f32,
    pub h: f32,
}

/// Výstup kreslenia: ciele myši, oblasti rolovania, polia, čo treba stiahnuť.
#[derive(Debug, Clone, Default)]
pub struct Snimka {
    pub ciele: Vec<Ciel>,
    pub oblasti: Vec<Oblast>,
    pub polia: Vec<PoleNaObrazovke>,
    pub plagaty: Vec<ZiadostObrazka>,
    pub program: Vec<(usize, u64)>,
    pub rozmiestnenie: Option<Rozmiestnenie>,
    /// stanice, ktoré TV program práve ukazuje (kľúč, stream_id) – program sa vyžiada po kreslení
    pub tv_program: Vec<(String, u64)>,
    /// pásy TV programu a jeho posun v tejto snímke (posun ďalšej snímky sa počíta z nich)
    pub tv_pasy: Vec<PasProgramu>,
    pub tv_posun: Option<f32>,
    pub w: f32,
    pub h: f32,
}

impl Snimka {
    /// Cieľ v bode (posledný nakreslený navrchu).
    pub fn ciel_v(&self, x: f32, y: f32) -> Option<&Ciel> {
        self.ciele.iter().rev().find(|c| c.obd.obsahuje(x, y))
    }

    /// Prvý cieľ s akciou.
    pub fn najdi(&self, a: &Akcia) -> Option<&Ciel> {
        self.ciele.iter().find(|c| &c.akcia == a)
    }

    fn oblast_v(&self, x: f32, y: f32, vodorovne: bool) -> Option<Oblast> {
        self.oblasti.iter().rev().find(|o| o.obd.obsahuje(x, y) && o.vodorovne == vodorovne).copied()
    }

    fn oblast(&self, rol: Rol) -> Option<Oblast> {
        self.oblasti.iter().find(|o| o.rol == rol).copied()
    }
}

/// Udalosť myši z okna (obrazové body okna; prepočet mierkou monitora tu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MysPc {
    Pohyb {
        x: f32,
        y: f32,
    },
    Stlacenie {
        x: f32,
        y: f32,
        shift: bool,
    },
    Pustenie {
        x: f32,
        y: f32,
    },
    Dvojklik {
        x: f32,
        y: f32,
    },
    /// pravé tlačidlo (pustenie) – kontextová ponuka
    Prave {
        x: f32,
        y: f32,
    },
    /// koliesko: zárezy (kladné = nadol / doprava), `vodorovne` = Shift+koliesko alebo vodorovné koliesko
    Koliesko {
        x: f32,
        y: f32,
        zarezy: f32,
        vodorovne: bool,
    },
    /// myš opustila okno
    Opustenie,
}

/// Príkaz kontextovej ponuky.
#[derive(Debug, Clone, PartialEq)]
pub enum PrikazPonuky {
    Detail(usize),
    Stiahnut(usize),
    Kopirovat(String),
    Oblubene(usize),
    Archiv(usize),
    /// TV program: stiahnuť hneď, vybrať stopy pred stiahnutím (stanica, začiatok relácie)
    TvStiahnut(usize, i64),
    TvStopy(usize, i64),
    Uloha(usize, AkciaStahovania),
    NavrhStiahnut(usize),
    NavrhOdobrat(usize),
}

/// Kontextová ponuka (pravé tlačidlo) v bode (body okna).
#[derive(Debug, Clone, PartialEq)]
pub struct Ponuka {
    pub x: f32,
    pub y: f32,
    pub polozky: Vec<(String, PrikazPonuky)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tahanie {
    Posuvnik { rol: Rol, od_bodu: f32, od_posunu: f32 },
    Pole(Fokus),
}

/// Naposledy otvorené.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Historia {
    Stanica(u64),
    Titul(DruhVod, u64),
}

/// Formulár nad obrazovkou riadenia (prihlásenie, voľba nastavení, účet na sťahovanie, meno účtu).
#[derive(Debug, Clone, Default, PartialEq)]
struct Formular {
    pre: &'static str,
    polia: Vec<PoleTextu>,
}

/// Stav okna PC.
#[derive(Debug)]
pub struct Pc {
    sekcia: SekciaPc,
    pohlad: Pohlad,
    kat: HashMap<SekciaPc, String>,
    vyber: HashMap<SekciaPc, usize>,
    rol: HashMap<Rol, f32>,
    hladat: PoleTextu,
    fokus: Fokus,
    pod_mysou: Option<Akcia>,
    stlacene: Option<Akcia>,
    zamerane: Option<Akcia>,
    /// zameranie klávesnicou je viditeľné (po Tab alebo šípke)
    klavesnica: bool,
    tahanie: Option<Tahanie>,
    ponuka: Option<Ponuka>,
    bublina: bool,
    mierka: f32,
    snimka: Snimka,
    kategorie_stanic: Vec<KategoriaXtream>,
    nacitane: bool,
    polozky: BTreeMap<(DruhVod, String), Vec<u64>>,
    vyziadane: BTreeSet<(DruhVod, String)>,
    vysledky: BTreeMap<DruhVod, (String, Option<Vec<u64>>)>,
    plagaty: BTreeMap<(DruhVod, u64), Plagat>,
    poradie_plagatov: std::collections::VecDeque<(DruhVod, u64)>,
    detail_plagat: Option<((DruhVod, u64), Plagat)>,
    detail_ziadost: Option<ZiadostObrazka>,
    loga: HashMap<usize, Plagat>,
    program: HashMap<usize, (Option<Relacia>, Option<Relacia>)>,
    program_vyziadany: HashSet<usize>,
    sezona: Option<u32>,
    diely: HashSet<String>,
    archiv_den: usize,
    archiv_vyber: Option<usize>,
    /// podpis radu sťahovaní (stavy a bajty) – prekresliť len pri zmene
    podpis_radu: u64,
    stopy_otvorene: Option<String>,
    uloha: Option<u64>,
    formular: Formular,
    historia: Vec<Historia>,
    poslane_obrazky: Vec<ZiadostObrazka>,
    /// televízny deň (posun od dnes) a pás, na ktorý sa má TV program posunúť, kým ho človek neposunie sám
    tv_den: i64,
    tv_skok: Option<u8>,
    /// stanice, na ktorých program pracovník práve čaká
    tv_poslane: Vec<(String, u64)>,
    volne_miesto: Option<fn(&Path) -> Option<u64>>,
    volne: Option<(i64, Option<u64>)>,
    priecinok: PathBuf,
    obraz: Vec<u32>,
    rozmer: (usize, usize),
}

impl Pc {
    fn nova(priecinok: &Path, volne_miesto: Option<fn(&Path) -> Option<u64>>) -> Pc {
        Pc {
            sekcia: SekciaPc::ZivaTv,
            pohlad: Pohlad::Zoznam,
            kat: HashMap::new(),
            vyber: HashMap::new(),
            rol: HashMap::new(),
            hladat: PoleTextu::default().s_najviac(80),
            fokus: Fokus::Nic,
            pod_mysou: None,
            stlacene: None,
            zamerane: None,
            klavesnica: false,
            tahanie: None,
            ponuka: None,
            bublina: false,
            mierka: 1.0,
            snimka: Snimka::default(),
            kategorie_stanic: Vec::new(),
            nacitane: false,
            polozky: BTreeMap::new(),
            vyziadane: BTreeSet::new(),
            vysledky: BTreeMap::new(),
            plagaty: BTreeMap::new(),
            poradie_plagatov: std::collections::VecDeque::new(),
            detail_plagat: None,
            detail_ziadost: None,
            loga: HashMap::new(),
            program: HashMap::new(),
            program_vyziadany: HashSet::new(),
            sezona: None,
            diely: HashSet::new(),
            archiv_den: 0,
            archiv_vyber: None,
            podpis_radu: 0,
            stopy_otvorene: None,
            uloha: None,
            formular: Formular::default(),
            historia: nacitaj_historiu(priecinok),
            poslane_obrazky: Vec::new(),
            tv_den: 0,
            tv_skok: Some(kreslenie::program::PAS_TERAZ),
            tv_poslane: Vec::new(),
            volne_miesto,
            volne: None,
            priecinok: priecinok.to_path_buf(),
            obraz: Vec::new(),
            rozmer: (0, 0),
        }
    }

    // ------------------------------------------------------------------------- čítanie (aj skúšky)

    /// Zoznam staníc už prišiel?
    pub fn ma_stanice(&self) -> bool {
        self.nacitane
    }

    pub fn sekcia(&self) -> SekciaPc {
        self.sekcia
    }

    pub fn pohlad(&self) -> Pohlad {
        self.pohlad
    }

    /// Posledná snímka (ciele myši, oblasti rolovania).
    pub fn snimka(&self) -> &Snimka {
        &self.snimka
    }

    /// Vybraná položka zoznamu sekcie.
    pub fn vybrana(&self) -> Option<usize> {
        self.vyber.get(&self.sekcia).copied()
    }

    /// Kľúč vybranej kategórie sekcie.
    pub fn kategoria(&self) -> &str {
        self.kat.get(&self.sekcia).map(String::as_str).unwrap_or(KAT_VSETKO)
    }

    pub fn posun(&self, r: Rol) -> f32 {
        self.rol.get(&r).copied().unwrap_or(0.0)
    }

    pub fn ponuka(&self) -> Option<&Ponuka> {
        self.ponuka.as_ref()
    }

    pub fn hladat(&self) -> &PoleTextu {
        &self.hladat
    }

    pub fn fokus(&self) -> Fokus {
        self.fokus
    }

    pub fn pod_mysou(&self) -> Option<&Akcia> {
        self.pod_mysou.as_ref()
    }

    /// Bublina nad prvkom je viditeľná.
    pub fn bublina(&self) -> bool {
        self.bublina
    }

    pub fn zamerane(&self) -> Option<&Akcia> {
        self.zamerane.as_ref()
    }

    /// Polia otvoreného formulára (skúšky).
    pub fn polia_formulara(&self) -> Vec<String> {
        self.formular.polia.iter().map(PoleTextu::text).collect()
    }

    /// Vybrané diely (id) v detaile seriálu.
    pub fn vybrane_diely(&self) -> usize {
        self.diely.len()
    }

    // ------------------------------------------------------------------------- odpovede

    pub(super) fn stanice_prisli(&mut self, kat: Vec<KategoriaXtream>) {
        self.kategorie_stanic = kat;
        self.nacitane = true;
        // nový zoznam staníc – indexy archívu a výberu by mohli ukazovať inam
        if matches!(self.pohlad, Pohlad::Archiv(_)) {
            self.pohlad = Pohlad::Zoznam;
        }
        self.vyber.remove(&SekciaPc::ZivaTv);
        self.vyber.remove(&SekciaPc::Archiv);
        self.loga.clear();
        self.program.clear();
        self.program_vyziadany.clear();
    }

    pub(super) fn polozky_prisli(&mut self, druh: DruhVod, kategoria: Option<String>, ids: Vec<u64>) {
        let k = kategoria.unwrap_or_else(|| KAT_VSETKO.to_string());
        self.polozky.insert((druh, k), ids);
    }

    pub(super) fn vysledky_prisli(&mut self, druh: DruhVod, ids: Vec<u64>) {
        if let Some(v) = self.vysledky.get_mut(&druh) {
            v.1 = Some(ids);
        }
    }

    pub(super) fn program_prisiel(&mut self, i: usize, td: (Option<Relacia>, Option<Relacia>)) {
        self.program.insert(i, td);
    }

    pub(super) fn obrazok_prisiel(&mut self, k: KlucObrazka, o: Plagat) {
        match k {
            KlucObrazka::Logo(i) => {
                if self.loga.len() >= 4 * NAJVIAC_PLAGATOV {
                    self.loga.clear();
                }
                self.loga.insert(i, o);
            }
            KlucObrazka::Plagat(d, id) => {
                if self.plagaty.insert((d, id), o).is_none() {
                    self.poradie_plagatov.push_back((d, id));
                }
                while self.poradie_plagatov.len() > NAJVIAC_PLAGATOV {
                    if let Some(k) = self.poradie_plagatov.pop_front() {
                        self.plagaty.remove(&k);
                    }
                }
            }
            KlucObrazka::Detail(d, id) => self.detail_plagat = Some(((d, id), o)),
        }
    }

    fn pridaj_historiu(&mut self, h: Historia) {
        self.historia.retain(|x| *x != h);
        self.historia.insert(0, h);
        self.historia.truncate(NAJVIAC_HISTORIE);
        let mut t = String::from("# ORCHIDEA: naposledy otvorené (čísla zo služby)\n");
        for h in &self.historia {
            match h {
                Historia::Stanica(id) => t.push_str(&format!("stanica {id}\n")),
                Historia::Titul(DruhVod::Filmy, id) => t.push_str(&format!("film {id}\n")),
                Historia::Titul(_, id) => t.push_str(&format!("serial {id}\n")),
            }
        }
        let _ = std::fs::write(self.priecinok.join(SUBOR_HISTORIE), t);
    }

    // ------------------------------------------------------------------------- pomocné

    fn obmedz_posun(&mut self, rol: Rol) {
        if let Some(o) = self.snimka.oblast(rol) {
            let okno = if o.vodorovne { o.obd.w } else { o.obd.h };
            let p = geometria::obmedz(self.posun(rol), o.obsah, okno);
            self.rol.insert(rol, p);
        }
    }

    fn rotuj(&mut self, rol: Rol, o: f32) {
        let p = self.posun(rol) + o;
        self.rol.insert(rol, p.max(0.0));
        self.obmedz_posun(rol);
    }

    /// Stav prvku na kreslenie.
    fn stav(&self, a: &Akcia, vypnuty: bool) -> orchidea_vzhlad::prvky::Stav {
        use orchidea_vzhlad::prvky::Stav;
        if vypnuty {
            Stav::Vypnuty
        } else if self.stlacene.as_ref() == Some(a) && self.pod_mysou.as_ref() == Some(a) {
            Stav::Stlaceny
        } else if self.pod_mysou.as_ref() == Some(a) {
            Stav::PodMysou
        } else if self.klavesnica && self.zamerane.as_ref() == Some(a) {
            Stav::Zamerany
        } else {
            Stav::Bezny
        }
    }

    /// Pole s fokusom.
    fn pole_mut(&mut self, f: Fokus) -> Option<&mut PoleTextu> {
        match f {
            Fokus::Nic => None,
            Fokus::Hladat => Some(&mut self.hladat),
            Fokus::Formular(i) => self.formular.polia.get_mut(i),
        }
    }

    fn znak_v_poli(&self, f: Fokus, x: f32) -> Option<usize> {
        let p = self.snimka.polia.iter().find(|p| p.fokus == f)?;
        Some(PoleTextu::znak_pri(&p.hranice, x))
    }
}

fn nacitaj_historiu(priecinok: &Path) -> Vec<Historia> {
    let Ok(t) = std::fs::read_to_string(priecinok.join(SUBOR_HISTORIE)) else { return Vec::new() };
    t.lines()
        .filter_map(|r| {
            let mut c = r.split_whitespace();
            match (c.next(), c.next().and_then(|x| x.parse::<u64>().ok())) {
                (Some("stanica"), Some(id)) => Some(Historia::Stanica(id)),
                (Some("film"), Some(id)) => Some(Historia::Titul(DruhVod::Filmy, id)),
                (Some("serial"), Some(id)) => Some(Historia::Titul(DruhVod::Serialy, id)),
                _ => None,
            }
        })
        .take(NAJVIAC_HISTORIE)
        .collect()
}

/// Kódy klávesov Windows (virtual-key), ktoré okno PC pozná – mapovanie je tu, aby sa dalo skúšať na Linuxe.
pub mod vk {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const ENTER: u32 = 0x0D;
    pub const ESC: u32 = 0x1B;
    pub const MEDZERA: u32 = 0x20;
    pub const PG_UP: u32 = 0x21;
    pub const PG_DN: u32 = 0x22;
    pub const END: u32 = 0x23;
    pub const HOME: u32 = 0x24;
    pub const VLAVO: u32 = 0x25;
    pub const HORE: u32 = 0x26;
    pub const VPRAVO: u32 = 0x27;
    pub const DOLE: u32 = 0x28;
    pub const DELETE: u32 = 0x2E;
    pub const F5: u32 = 0x74;
    pub const F11: u32 = 0x7A;
}

impl Riadenie {
    /// Zapne okno PC (Windows): obsah, myš a klávesy idú cez vrstvu PC; `volne_miesto` = voľné miesto na disku
    /// priečinka sťahovania (Windows `GetDiskFreeSpaceExW`).
    pub fn zapni_pc(&mut self, volne_miesto: Option<fn(&Path) -> Option<u64>>) {
        let mut pc = Pc::nova(&self.priecinok, volne_miesto);
        pc.nacitane = !self.stanice.is_empty();
        self.pc = Some(Box::new(pc));
        self.zmena = true;
    }

    /// Stav okna PC (skúšky).
    pub fn pc(&self) -> Option<&Pc> {
        self.pc.as_deref()
    }

    fn p(&mut self) -> &mut Pc {
        self.pc.as_deref_mut().expect("okno PC je zapnuté")
    }

    fn pr(&self) -> &Pc {
        self.pc.as_deref().expect("okno PC je zapnuté")
    }

    /// Píše sa do poľa (Ctrl+V vloží zo schránky)?
    pub fn pc_pise(&self) -> bool {
        self.pc.as_deref().is_some_and(|p| p.fokus != Fokus::Nic)
    }

    /// Kurzor myši nad prvkom pod ňou.
    pub fn pc_kurzor(&self) -> KurzorPc {
        let Some(p) = self.pc.as_deref() else { return KurzorPc::Sipka };
        if matches!(p.tahanie, Some(Tahanie::Pole(_))) {
            return KurzorPc::Text;
        }
        let a = p.pod_mysou.as_ref();
        p.snimka.ciele.iter().rev().find(|c| Some(&c.akcia) == a).map(|c| c.kurzor).unwrap_or(KurzorPc::Sipka)
    }

    /// Obraz okna `w × h` obrazových bodov v mierke monitora `mierka` (0xRRGGBB po riadkoch) – nový len po zmene.
    pub fn pc_obraz(&mut self, w: usize, h: usize, mierka: f32) -> &[u32] {
        let (w, h) = (w.max(1), h.max(1));
        let mierka = if mierka.is_finite() && mierka > 0.25 { mierka } else { 1.0 };
        let p = self.pr();
        if self.zmena || p.rozmer != (w, h) || (p.mierka - mierka).abs() > 1e-3 {
            let okolie = self.tema_pc().okolie;
            let k = self.pc_kresli(w as f32 / mierka, h as f32 / mierka, mierka);
            let mut obraz = std::mem::take(&mut self.p().obraz);
            obraz.clear();
            obraz.resize(w * h, okolie);
            let (kw, kh) = (k.p.sirka.min(w), k.p.vyska.min(h));
            for y in 0..kh {
                obraz[y * w..y * w + kw].copy_from_slice(&k.p.body[y * k.p.sirka..y * k.p.sirka + kw]);
            }
            let p = self.p();
            p.obraz = obraz;
            p.rozmer = (w, h);
        }
        &self.pr().obraz
    }

    /// Nakreslí okno `w × h` bodov v mierke (snímka cieľov sa obnoví; obrázky a program sa vyžiadajú).
    pub fn pc_kresli(&mut self, w: f32, h: f32, mierka: f32) -> Kreslic {
        let mut s = Snimka { w, h, ..Snimka::default() };
        self.pc_priprav();
        self.pc_volne_miesto();
        let k = {
            let p = self.pr();
            let mut k = Kreslic::novy(w, h, mierka, self.tema_pc().okolie);
            self.kresli_pc(p, &mut k, &mut s);
            k
        };
        {
            let p = self.p();
            p.mierka = mierka;
            if let Some(y) = s.tv_posun {
                p.rol.insert(Rol::TvProgram, y);
            }
            p.snimka = s;
            for r in [Rol::Kategorie, Rol::Obsah, Rol::Detail, Rol::TvStanice, Rol::TvProgram, Rol::Formular]
            {
                p.obmedz_posun(r);
            }
        }
        self.zmena = false;
        self.pc_po_kresleni();
        k
    }

    /// Snímka okna do PNG (skúška v CI: `--snimka`).
    pub fn pc_uloz_snimku(&mut self, cesta: &Path, w: f32, h: f32) -> std::io::Result<()> {
        self.pc_kresli(w, h, 1.0).uloz_png(cesta)
    }

    fn pc_volne_miesto(&mut self) {
        let teraz = self.teraz();
        let cesta = self.nastavenia.priecinok.clone();
        let p = self.p();
        if let Some(f) = p.volne_miesto
            && p.volne.is_none_or(|(t, _)| (teraz - t).abs() >= 30)
        {
            p.volne = Some((teraz, f(&cesta)));
        }
    }

    /// Po kreslení: kategórie a položky VOD, plagáty a logá viditeľných kariet, program viditeľných staníc,
    /// program stanice v TV programe – len čo chýba (šetrne, jedna požiadavka naraz na pozadí).
    fn pc_po_kresleni(&mut self) {
        use crate::pracovnik::Poziadavka;
        let sekcia = self.pr().sekcia;
        if let Some(druh) = sekcia.druh() {
            if self.vod_udaje.is_none() && !self.vod_caka && self.ucet.is_some() {
                self.vod_caka = true;
                self.pracovnik.poziadaj(Poziadavka::KategorieVod);
            }
            let k = self.pr().kategoria().to_string();
            let kluc = (druh, k.clone());
            let ma = self.pr().polozky.contains_key(&kluc) || self.pr().vyziadane.contains(&kluc);
            if !ma && k != KAT_HISTORIA && k != KAT_VYSLEDKY && self.pr().pohlad == Pohlad::Zoznam {
                let oblubene = (k == KAT_OBLUBENE).then(|| self.oblubene.ids(druh));
                let kategoria = (k != KAT_VSETKO).then_some(k);
                self.p().vyziadane.insert(kluc);
                self.pracovnik.poziadaj(Poziadavka::Polozky { druh, kategoria, oblubene });
            }
        }
        // program teraz/ďalej: viditeľné stanice bez programu (alebo s programom, ktorý už skončil)
        let teraz = self.teraz();
        let p = self.p();
        let skoncene: Vec<usize> = p
            .program
            .iter()
            .filter(|(_, (t, _))| t.as_ref().is_some_and(|r| r.koniec.is_some_and(|k| k <= teraz)))
            .map(|(i, _)| *i)
            .collect();
        for i in skoncene {
            p.program.remove(&i);
            p.program_vyziadany.remove(&i);
        }
        let program: Vec<(usize, u64)> =
            p.snimka.program.iter().copied().filter(|(i, _)| !p.program_vyziadany.contains(i)).collect();
        for (i, _) in &program {
            p.program_vyziadany.insert(*i);
        }
        let mut obrazky = p.snimka.plagaty.clone();
        obrazky.extend(p.detail_ziadost.clone());
        let nove_obrazky = (obrazky != p.poslane_obrazky).then(|| {
            p.poslane_obrazky.clone_from(&obrazky);
            obrazky
        });
        if !program.is_empty() {
            self.pracovnik.poziadaj(Poziadavka::Program(program));
        }
        if let Some(o) = nove_obrazky {
            self.pracovnik.nastav_obrazky(o);
        }
        // TV program: len stanice, ktoré sú práve vidieť a program nemajú (pri rýchlom posune sa preskočené stanice
        // servera nepýtajú); po chybe servera znova až po pokoji
        let mut chybaju: Vec<(String, u64)> = Vec::new();
        for (k, id) in self.pr().snimka.tv_program.clone() {
            let ma = match self.program_tv_znova.get(&k) {
                Some(kedy) => *kedy > teraz,
                None => self.program_tv.contains_key(&k),
            };
            if !ma {
                chybaju.push((k, id));
            }
        }
        if chybaju != self.pr().tv_poslane {
            self.p().tv_poslane.clone_from(&chybaju);
            self.pracovnik.nastav_program_tv(chybaju);
        }
    }

    /// Detail titulu prišiel (okno PC).
    pub(super) fn pc_detail_prisiel(&mut self, druh: DruhVod, id: u64, r: Result<DetailTitulu, Chyba>) {
        if self.pr().pohlad != Pohlad::Detail(druh, id) {
            return;
        }
        match r {
            Ok(d) => {
                let sirka = (geometria::SIRKA_PLAGATU_DETAILU * self.pr().mierka).ceil() as usize;
                let ziadost = super::udaje::plagat_detailu(&d).map(|a| ZiadostObrazka {
                    kluc: KlucObrazka::Detail(druh, id),
                    adresa: a.to_string(),
                    sirka,
                });
                if let DetailTitulu::Serial(s) = &d {
                    let prva = s.serie().first().copied();
                    self.p().sezona = prva;
                }
                self.detail = Some((druh, id, d));
                let p = self.p();
                p.diely.clear();
                if let Some(z) = &ziadost {
                    self.pracovnik.pridaj_obrazky(vec![z.clone()]);
                }
                self.p().detail_ziadost = ziadost;
            }
            Err(e) => {
                self.hlas(crate::rozhranie::text_chyby(&e));
                self.p().pohlad = Pohlad::Zoznam;
            }
        }
        self.zmena = true;
    }

    /// Rad sťahovaní sa zmenil (stav, priebeh)? Potom prekresliť – inak nič (chladné).
    pub(super) fn pc_zmena_radu(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for u in self.rad.snimka() {
            u.id.hash(&mut h);
            std::mem::discriminant(&u.stav).hash(&mut h);
            u.pokrok.bajtov.hash(&mut h);
            u.pokrok.segment.hash(&mut h);
            u.pokrok.rychlost_bps.hash(&mut h);
        }
        self.navrh.len().hash(&mut h);
        let podpis = h.finish();
        let p = self.p();
        if p.podpis_radu != podpis {
            p.podpis_radu = podpis;
            self.zmena = true;
        }
    }

    /// Uplynul čas bubliny – ukáže sa.
    pub(super) fn pc_pokoj(&mut self) -> bool {
        let p = self.p();
        if p.pod_mysou.is_some() && !p.bublina {
            p.bublina = true;
            self.zmena = true;
        }
        self.zmena
    }

    // ------------------------------------------------------------------------- myš

    /// Myš (obrazové body okna); `true` = prekresliť.
    pub fn pc_mys(&mut self, m: MysPc) -> bool {
        if self.pc.is_none() {
            return false;
        }
        self.cas();
        let mi = self.pr().mierka.max(0.25);
        let b = |x: f32, y: f32| (x / mi, y / mi);
        match m {
            MysPc::Pohyb { x, y } => {
                let (x, y) = b(x, y);
                self.pc_pohyb(x, y);
            }
            MysPc::Stlacenie { x, y, shift } => {
                let (x, y) = b(x, y);
                self.pc_stlacenie(x, y, shift);
            }
            MysPc::Pustenie { x, y } => {
                let (x, y) = b(x, y);
                let p = self.p();
                p.tahanie = None;
                let pod = p.snimka.ciel_v(x, y).filter(|c| !c.vypnuty).map(|c| c.akcia.clone());
                if let Some(a) = p.stlacene.take() {
                    self.zmena = true;
                    if pod.as_ref() == Some(&a) {
                        self.pc_aktivuj(a);
                    }
                }
            }
            MysPc::Dvojklik { x, y } => {
                let (x, y) = b(x, y);
                self.pc_dvojklik(x, y);
            }
            MysPc::Prave { x, y } => {
                let (x, y) = b(x, y);
                self.pc_prave(x, y);
            }
            MysPc::Koliesko { x, y, zarezy, vodorovne } => {
                let (x, y) = b(x, y);
                let p = self.p();
                p.bublina = false;
                p.ponuka = None;
                let o = p.snimka.oblast_v(x, y, vodorovne).or_else(|| p.snimka.oblast_v(x, y, !vodorovne));
                if let Some(o) = o {
                    if o.rol == Rol::TvProgram {
                        p.tv_skok = None;
                    }
                    let pred = p.posun(o.rol);
                    p.rotuj(o.rol, zarezy * ZAREZ);
                    if (p.posun(o.rol) - pred).abs() > 0.01 {
                        self.zmena = true;
                    }
                }
            }
            MysPc::Opustenie => {
                let p = self.p();
                if p.pod_mysou.take().is_some() || p.bublina {
                    p.bublina = false;
                    self.zmena = true;
                }
            }
        }
        self.zmena
    }

    fn pc_pohyb(&mut self, x: f32, y: f32) {
        let p = self.p();
        match p.tahanie {
            Some(Tahanie::Posuvnik { rol, od_bodu, od_posunu }) => {
                if let Some(o) = p.snimka.oblast(rol) {
                    let (bod, dlzka) = if o.vodorovne { (x, o.obd.w) } else { (y, o.obd.h) };
                    let n = geometria::posun_tahanim(od_posunu, bod - od_bodu, dlzka, o.obsah);
                    if rol == Rol::TvProgram {
                        p.tv_skok = None;
                    }
                    p.rol.insert(rol, n);
                    self.zmena = true;
                }
                return;
            }
            Some(Tahanie::Pole(f)) => {
                if let Some(i) = p.znak_v_poli(f, x)
                    && let Some(pole) = p.pole_mut(f)
                {
                    pole.tahaj(i);
                    self.zmena = true;
                }
                return;
            }
            None => {}
        }
        let ciel = p.snimka.ciel_v(x, y);
        let a = ciel.filter(|c| !c.vypnuty || c.bublina.is_some()).map(|c| c.akcia.clone());
        let bublina = ciel.is_some_and(|c| c.bublina.is_some());
        if a != p.pod_mysou {
            p.pod_mysou = a;
            p.bublina = false;
            self.zmena = true;
            self.pokoj = bublina.then_some(BUBLINA_MS);
        }
    }

    fn pc_stlacenie(&mut self, x: f32, y: f32, shift: bool) {
        self.zmena = true;
        let p = self.p();
        p.bublina = false;
        p.klavesnica = false;
        let ciel = p.snimka.ciel_v(x, y).cloned();
        if p.ponuka.is_some() {
            match ciel.as_ref().map(|c| &c.akcia) {
                Some(Akcia::Ponuka(_)) => p.stlacene = ciel.map(|c| c.akcia),
                _ => p.ponuka = None,
            }
            return;
        }
        let Some(c) = ciel.filter(|c| !c.vypnuty) else {
            p.fokus = Fokus::Nic;
            self.hlasenie = None;
            return;
        };
        if c.akcia != Akcia::ZavrietHlasenie && !matches!(c.akcia, Akcia::Tlacidlo(_)) {
            self.hlasenie = None;
        }
        let p = self.p();
        p.zamerane = Some(c.akcia.clone());
        let fokus_pola = match c.akcia {
            Akcia::Hladat => Some(Fokus::Hladat),
            Akcia::Pole(i) => Some(Fokus::Formular(i)),
            _ => None,
        };
        if let Some(f) = fokus_pola {
            p.fokus = f;
            if let Some(i) = p.znak_v_poli(f, x)
                && let Some(pole) = p.pole_mut(f)
            {
                pole.klik(i, shift);
            }
            p.tahanie = Some(Tahanie::Pole(f));
            return;
        }
        if !matches!(c.akcia, Akcia::VymazHladanie) {
            p.fokus = Fokus::Nic;
        }
        match c.akcia {
            Akcia::Posuvnik(rol) => {
                let o = p.snimka.oblast(rol);
                let bod = if o.is_some_and(|o| o.vodorovne) { x } else { y };
                p.tahanie = Some(Tahanie::Posuvnik { rol, od_bodu: bod, od_posunu: p.posun(rol) });
            }
            Akcia::StopaPosuvnika(rol) => {
                if let Some(o) = p.snimka.oblast(rol) {
                    let okno = if o.vodorovne { o.obd.w } else { o.obd.h };
                    let stopa = geometria::stopa(o.obd, o.vodorovne);
                    let u = geometria::uchop(stopa, o.obsah, p.posun(rol), o.vodorovne);
                    let pred = u.is_some_and(|u| if o.vodorovne { x < u.x } else { y < u.y });
                    p.rotuj(rol, if pred { -okno * 0.9 } else { okno * 0.9 });
                }
            }
            a if a.pri_stlaceni() => self.pc_aktivuj(a),
            a => p.stlacene = Some(a),
        }
    }

    fn pc_dvojklik(&mut self, x: f32, y: f32) {
        let p = self.p();
        let Some(c) = p.snimka.ciel_v(x, y).cloned().filter(|c| !c.vypnuty) else { return };
        match c.akcia {
            Akcia::Polozka(i) => {
                self.zmena = true;
                self.pc_otvor(i);
            }
            Akcia::Relacia(j) => self.pc_aktivuj(Akcia::StiahnutRelaciu(j)),
            Akcia::Hladat | Akcia::Pole(_) => {
                let f = if let Akcia::Pole(i) = c.akcia { Fokus::Formular(i) } else { Fokus::Hladat };
                if let Some(i) = p.znak_v_poli(f, x)
                    && let Some(pole) = p.pole_mut(f)
                {
                    pole.vyber_slovo(i);
                    self.zmena = true;
                }
            }
            // druhé stlačenie tlačidla (dvojklik) = ďalšie stlačenie, nie dvojité otvorenie
            _ => self.pc_stlacenie(x, y, false),
        }
    }

    fn pc_prave(&mut self, x: f32, y: f32) {
        self.zmena = true;
        let p = self.p();
        p.ponuka = None;
        p.bublina = false;
        let polozky = match p.snimka.ciel_v(x, y).map(|c| c.akcia.clone()) {
            Some(Akcia::Polozka(i)) => {
                let s = p.sekcia;
                p.vyber.insert(s, i);
                self.pc_ponuka_pre(i)
            }
            Some(Akcia::TvBunka(st, od)) => self.pc_ponuka_relacie(st, od),
            _ => return,
        };
        if !polozky.is_empty() {
            self.p().ponuka = Some(Ponuka { x, y, polozky });
        }
    }

    // ------------------------------------------------------------------------- klávesnica

    /// Kláves (kód Windows virtual-key) so Shift a Ctrl; `true` = prekresliť.
    pub fn pc_klaves(&mut self, kod: u32, shift: bool, ctrl: bool) -> bool {
        if self.pc.is_none() {
            return false;
        }
        self.cas();
        self.zmena = true;
        let p = self.p();
        p.bublina = false;
        if kod == vk::ESC && p.ponuka.take().is_some() {
            return true;
        }
        let fokus = p.fokus;
        if fokus != Fokus::Nic && self.pc_klaves_pola(fokus, kod, shift, ctrl) {
            return true;
        }
        let p = self.p();
        match (kod, ctrl) {
            (vk::TAB, _) => {
                p.klavesnica = true;
                self.pc_tab(shift);
            }
            (k, true) if k == u32::from(b'F') => {
                p.fokus = Fokus::Hladat;
                p.hladat.vyber_vsetko();
            }
            (vk::F5, _) => self.pc_aktivuj(Akcia::Obnovit),
            (vk::ESC, _) => self.pc_esc(),
            (vk::ENTER | vk::MEDZERA, _) => {
                let z = p.zamerane.clone().filter(|_| p.klavesnica);
                match z {
                    Some(Akcia::Polozka(i)) => self.pc_otvor(i),
                    Some(a) => self.pc_aktivuj(a),
                    None if kod == vk::ENTER => {
                        let vyber = p.vyber.get(&p.sekcia).copied().filter(|_| p.pohlad == Pohlad::Zoznam);
                        if self.pc_formular_otvoreny() {
                            self.pc_aktivuj(Akcia::Tlacidlo(0));
                        } else if let Some(i) = vyber {
                            self.pc_otvor(i);
                        }
                    }
                    None => {}
                }
            }
            (
                vk::HORE | vk::DOLE | vk::VLAVO | vk::VPRAVO | vk::PG_UP | vk::PG_DN | vk::HOME | vk::END,
                _,
            ) => self.pc_sipka(kod),
            (vk::BACK, _) => self.pc_esc(),
            (vk::DELETE, _) => {
                // Delete na vybranej položke návrhu = Odobrať
                if let (SekciaPc::Navrh, Some(i)) = (p.sekcia, p.vyber.get(&SekciaPc::Navrh).copied()) {
                    self.pc_aktivuj(Akcia::NavrhOdobrat(i));
                    let n = self.navrh.len();
                    let p = self.p();
                    if n == 0 {
                        p.vyber.remove(&SekciaPc::Navrh);
                    } else {
                        p.vyber.insert(SekciaPc::Navrh, i.min(n - 1));
                    }
                }
            }
            _ => self.zmena = false,
        }
        self.zmena
    }

    /// Kláves v poli na písanie; `false` = pole ho nespracovalo (Tab, Esc …).
    fn pc_klaves_pola(&mut self, f: Fokus, kod: u32, shift: bool, ctrl: bool) -> bool {
        let mut kopia = None;
        let mut enter = false;
        let Some(pole) = self.p().pole_mut(f) else { return false };
        match (kod, ctrl) {
            (vk::BACK, _) => pole.backspace(ctrl),
            (vk::DELETE, _) => pole.delete(ctrl),
            (vk::VLAVO, _) => pole.vlavo(shift, ctrl),
            (vk::VPRAVO, _) => pole.vpravo(shift, ctrl),
            (vk::HOME, _) => pole.zaciatok(shift),
            (vk::END, _) => pole.koniec(shift),
            (k, true) if k == u32::from(b'A') => pole.vyber_vsetko(),
            (k, true) if k == u32::from(b'C') => kopia = pole.kopiruj(),
            (k, true) if k == u32::from(b'X') => kopia = pole.vystrihni(),
            (vk::ENTER, _) => enter = true,
            // medzera príde ako znak (WM_CHAR) – nie je to stlačenie zameraného prvku
            (vk::MEDZERA, false) => return true,
            (vk::ESC, _) if f == Fokus::Hladat => {
                if pole.je_prazdne() {
                    self.p().fokus = Fokus::Nic;
                } else {
                    *pole = PoleTextu::default().s_najviac(80);
                    self.pc_hladanie_zmenene();
                }
                return true;
            }
            _ => return false,
        }
        if let Some(t) = kopia {
            self.ziadost = Some(super::ZiadostOkna::Kopiruj(t));
        }
        if enter {
            match f {
                Fokus::Hladat => self.pc_hladaj_na_serveri(),
                _ => self.pc_aktivuj(Akcia::Tlacidlo(0)),
            }
        } else if f == Fokus::Hladat {
            self.pc_hladanie_zmenene();
        }
        true
    }

    /// Napísaný znak (WM_CHAR).
    pub fn pc_znak(&mut self, c: char) -> bool {
        if c.is_control() || self.pc.is_none() {
            return false;
        }
        let f = self.pr().fokus;
        let Some(pole) = self.p().pole_mut(f) else { return false };
        pole.vloz(&c.to_string());
        if f == Fokus::Hladat {
            self.pc_hladanie_zmenene();
        }
        self.zmena = true;
        true
    }

    /// Text zo schránky (Ctrl+V) do poľa s fokusom.
    pub fn pc_vloz(&mut self, t: &str) -> bool {
        if self.pc.is_none() {
            return false;
        }
        let f = self.pr().fokus;
        let Some(pole) = self.p().pole_mut(f) else { return false };
        pole.vloz(t);
        if f == Fokus::Hladat {
            self.pc_hladanie_zmenene();
        }
        self.zmena = true;
        true
    }

    fn pc_tab(&mut self, spat: bool) {
        let p = self.p();
        let ciele: Vec<Akcia> = {
            let mut v: Vec<Akcia> = Vec::new();
            // otvorený formulár: len jeho prvky (za clonou)
            let od = p.snimka.ciele.iter().rposition(|c| c.akcia == Akcia::Clona).map_or(0, |i| i + 1);
            for c in p.snimka.ciele[od..].iter().filter(|c| !c.vypnuty && c.akcia.tabulatorom()) {
                // zo zoznamov len vybraná (alebo prvá viditeľná) položka a kategória
                let jedna = matches!(c.akcia, Akcia::Polozka(_) | Akcia::Kategoria(_));
                if jedna && v.iter().any(|x| std::mem::discriminant(x) == std::mem::discriminant(&c.akcia)) {
                    continue;
                }
                let a = match c.akcia {
                    Akcia::Polozka(i) => Akcia::Polozka(p.vyber.get(&p.sekcia).copied().unwrap_or(i)),
                    ref a => a.clone(),
                };
                if !v.contains(&a) {
                    v.push(a);
                }
            }
            v
        };
        if ciele.is_empty() {
            return;
        }
        let n = ciele.len();
        let i = p.zamerane.as_ref().and_then(|z| ciele.iter().position(|c| c == z));
        let nove = match (i, spat) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        let a = ciele[nove].clone();
        p.fokus = match a {
            Akcia::Hladat => Fokus::Hladat,
            Akcia::Pole(i) => Fokus::Formular(i),
            _ => Fokus::Nic,
        };
        if let Some(pole) = p.pole_mut(p.fokus) {
            pole.vyber_vsetko();
        }
        if let Akcia::Polozka(i) = a {
            p.vyber.insert(p.sekcia, i);
        }
        p.zamerane = Some(a);
    }

    fn pc_esc(&mut self) {
        if self.pc_formular_otvoreny() {
            return self.pc_aktivuj(Akcia::Tlacidlo(1));
        }
        if self.pr().pohlad != Pohlad::Zoznam {
            return self.pc_aktivuj(Akcia::Spat);
        }
        let p = self.p();
        if !p.hladat.je_prazdne() {
            p.hladat = PoleTextu::default().s_najviac(80);
            self.pc_hladanie_zmenene();
        } else {
            p.zamerane = None;
            p.klavesnica = false;
        }
    }

    /// Šípky a stránkovanie vo vybranom zozname (mriežka: ← → po jednej, ↑ ↓ po riadku).
    fn pc_sipka(&mut self, kod: u32) {
        let n = self.pc_pocet();
        let p = self.p();
        p.klavesnica = true;
        if n == 0 {
            return;
        }
        let r =
            p.snimka.rozmiestnenie.unwrap_or(Rozmiestnenie { stlpcov: 1, vyska_riadka: RIADOK, okno: 400.0 });
        let stlpcov = r.stlpcov.max(1);
        let na_stranu = ((r.okno / r.vyska_riadka).floor() as usize).max(1) * stlpcov;
        let i = p.vyber.get(&p.sekcia).copied();
        let nove = match (kod, i) {
            (_, None) => 0,
            (vk::VLAVO, Some(i)) => i.saturating_sub(1),
            (vk::VPRAVO, Some(i)) => i + 1,
            (vk::HORE, Some(i)) => i.saturating_sub(stlpcov),
            (vk::DOLE, Some(i)) => i + stlpcov,
            (vk::PG_UP, Some(i)) => i.saturating_sub(na_stranu),
            (vk::PG_DN, Some(i)) => i + na_stranu,
            (vk::HOME, _) => 0,
            (vk::END, _) => n - 1,
            (_, Some(i)) => i,
        }
        .min(n - 1);
        p.vyber.insert(p.sekcia, nove);
        p.zamerane = Some(Akcia::Polozka(nove));
        // výber vždy viditeľný
        let riadok = (nove / stlpcov) as f32 * r.vyska_riadka;
        let posun = p.posun(Rol::Obsah);
        if riadok < posun {
            p.rol.insert(Rol::Obsah, riadok);
        } else if riadok + r.vyska_riadka > posun + r.okno {
            p.rol.insert(Rol::Obsah, riadok + r.vyska_riadka - r.okno);
        }
        p.obmedz_posun(Rol::Obsah);
    }
}
