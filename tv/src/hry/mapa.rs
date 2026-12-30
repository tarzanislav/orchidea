//! **Kde leží obec?** (H436, kap. 2.3) – mapa Slovenska alebo Česka s krajmi; hra napíše obec, hráč posúva
//! zameriavač šípkami a potvrdí OK. Body podľa vzdialenosti po veľkej kružnici (haversine). Krok zameriavača sa
//! pri návrate šípkou opačným smerom zmenší na polovicu (hrubý → jemný posun) a po troch krokoch tým istým smerom
//! zase zväčší. V Pokojnom tempe sa hodnotí kraj (krajské mestá, dole meno kraja pod zameriavačom).
//!
//! **Údaje:** zoznam obcí a krajov so súradnicami (Wikidata, CC0, presnosť 0,1° ≈ 10 km – súbor
//! `obce-sk-cz.tsv`, ten istý ako okno Počasia); dá ho hostiteľ. **Obrys krajov** sa odvodí vlastným algoritmom
//! z bodov obcí (návrh kap. 2.3 (a), žiadny nový zdroj): každý uzol mriežky 0,1° dostane kraj s najväčším podielom
//! jeho obcí (podiel z obcí kraja – aj Praha s jednou obcou), jemná mriežka 0,01° priradí každej bunke najbližší
//! uzol do 0,09° (Voronoiho rozdelenie orezané dosahom), diery vnútri krajiny vyplní rozširovanie od susedov.
//! Hranice sú približné (≈ 5–10 km); na hru to stačí. Okresné mestá sú vlastný zoznam (overený proti údajom).
//!
//! **Teplo:** mapa je statický obraz pripravený raz pre rozmer obrazovky; prekresľuje sa len po klávese.

use super::casovac::{Casovac, Tik, VolbaCasu};
use super::kviz::{OdozvaKvizu, ZvukKvizu};
use super::profil::Profil;
use super::ramec::{Faza, Odozva, Ramec};
use super::rychlopocty::Nahoda;
use super::skore::Skore;
use crate::kreslenie::Vzhlad;
use crate::s3::detail::skrat;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, Farba, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{rozstup_riadkov, zalom};
use std::cell::RefCell;

const H: f32 = 1080.0;
/// Úloh v hre (menej, ak je menej miest – krajské mestá SK).
pub const ULOH: usize = 10;
/// Krok jemnej mriežky krajov (stupne šírky; dĺžka je prepočítaná, bunky sú na obrazovke štvorcové).
const KROK_MRIEZKY: f64 = 0.01;
/// Dosah uzla 0,1° (stupne šírky) – ďalej je mimo krajiny.
const DOSAH: f64 = 0.09;
/// Polomer Zeme (km) pre haversine.
const POLOMER_KM: f64 = 6371.0;
/// Najmenší krok zameriavača (km).
const NAJMENSI_KROK_KM: f64 = 2.0;
/// Bez kraja (mimo krajiny).
const MIMO: u8 = u8::MAX;

/// Okresné mestá Slovenska (`*` = krajské mesto).
const MESTA_SK: &[&str] = &[
    "*Bratislava",
    "Malacky",
    "Pezinok",
    "Senec",
    "Dunajská Streda",
    "Galanta",
    "Hlohovec",
    "Piešťany",
    "Senica",
    "Skalica",
    "*Trnava",
    "Bánovce nad Bebravou",
    "Ilava",
    "Myjava",
    "Nové Mesto nad Váhom",
    "Partizánske",
    "Považská Bystrica",
    "Prievidza",
    "Púchov",
    "*Trenčín",
    "Komárno",
    "Levice",
    "*Nitra",
    "Nové Zámky",
    "Šaľa",
    "Topoľčany",
    "Zlaté Moravce",
    "Bytča",
    "Čadca",
    "Dolný Kubín",
    "Kysucké Nové Mesto",
    "Liptovský Mikuláš",
    "Martin",
    "Námestovo",
    "Ružomberok",
    "Turčianske Teplice",
    "Tvrdošín",
    "*Žilina",
    "*Banská Bystrica",
    "Banská Štiavnica",
    "Brezno",
    "Detva",
    "Krupina",
    "Lučenec",
    "Poltár",
    "Revúca",
    "Rimavská Sobota",
    "Veľký Krtíš",
    "Zvolen",
    "Žarnovica",
    "Žiar nad Hronom",
    "Bardejov",
    "Humenné",
    "Kežmarok",
    "Levoča",
    "Medzilaborce",
    "Poprad",
    "*Prešov",
    "Sabinov",
    "Snina",
    "Stará Ľubovňa",
    "Stropkov",
    "Svidník",
    "Vranov nad Topľou",
    "Gelnica",
    "*Košice",
    "Michalovce",
    "Rožňava",
    "Sobrance",
    "Spišská Nová Ves",
    "Trebišov",
];

/// Okresní města Česka (`*` = krajské město; kraj za `|` len pri rovnakých menách obcí).
const MESTA_CZ: &[&str] = &[
    "*Praha",
    "Benešov|Středočeský kraj",
    "Beroun",
    "Kladno|Středočeský kraj",
    "Kolín",
    "Kutná Hora",
    "Mělník",
    "Mladá Boleslav",
    "Nymburk",
    "Příbram",
    "Rakovník",
    "*České Budějovice",
    "Český Krumlov",
    "Jindřichův Hradec",
    "Písek|Jihočeský kraj",
    "Prachatice",
    "Strakonice",
    "Tábor",
    "Domažlice",
    "Klatovy",
    "*Plzeň",
    "Rokycany",
    "Tachov|Plzeňský kraj",
    "Cheb",
    "*Karlovy Vary",
    "Sokolov",
    "Děčín",
    "Chomutov",
    "Litoměřice",
    "Louny",
    "Most",
    "Teplice",
    "*Ústí nad Labem",
    "Česká Lípa",
    "Jablonec nad Nisou",
    "*Liberec",
    "Semily",
    "*Hradec Králové",
    "Jičín",
    "Náchod",
    "Rychnov nad Kněžnou",
    "Trutnov",
    "Chrudim",
    "*Pardubice",
    "Svitavy",
    "Ústí nad Orlicí",
    "Havlíčkův Brod",
    "*Jihlava",
    "Pelhřimov",
    "Třebíč",
    "Žďár nad Sázavou",
    "Blansko",
    "*Brno",
    "Břeclav",
    "Hodonín",
    "Vyškov",
    "Znojmo",
    "Jeseník",
    "*Olomouc",
    "Prostějov",
    "Přerov",
    "Šumperk",
    "Kroměříž",
    "Uherské Hradiště",
    "Vsetín",
    "*Zlín",
    "Bruntál",
    "Frýdek-Místek",
    "Karviná",
    "Nový Jičín",
    "Opava",
    "*Ostrava",
];

/// Krajina mapy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Krajina {
    Slovensko,
    Cesko,
}

impl Krajina {
    pub const VSETKY: [Krajina; 2] = [Krajina::Slovensko, Krajina::Cesko];

    /// Kód v zozname obcí.
    pub fn kod(self) -> &'static str {
        match self {
            Krajina::Slovensko => "SK",
            Krajina::Cesko => "CZ",
        }
    }

    pub fn kluc_textu(self) -> &'static str {
        match self {
            Krajina::Slovensko => "hry.mapa.slovensko",
            Krajina::Cesko => "hry.mapa.cesko",
        }
    }

    fn mesta(self) -> &'static [&'static str] {
        match self {
            Krajina::Slovensko => MESTA_SK,
            Krajina::Cesko => MESTA_CZ,
        }
    }
}

/// Obec zo zoznamu.
#[derive(Clone, Debug, PartialEq)]
pub struct Obec {
    pub meno: String,
    /// index kraja v [`Mapa::kraje`]
    pub kraj: u8,
    pub sirka: f64,
    pub dlzka: f64,
}

/// Mapa jednej krajiny: obce, kraje a mriežka krajov (obrys odvodený z bodov obcí).
#[derive(Clone, Debug)]
pub struct Mapa {
    pub krajina: Krajina,
    pub kraje: Vec<String>,
    pub obce: Vec<Obec>,
    /// indexy okresných miest v `obce`
    pub mesta: Vec<usize>,
    /// indexy krajských miest v `obce`
    pub krajske: Vec<usize>,
    /// severozápadný roh mriežky (šírka, dĺžka) a krok buniek (šírka, dĺžka)
    sever: f64,
    zapad: f64,
    krok_s: f64,
    krok_d: f64,
    /// bunky po riadkoch od severu: index kraja alebo [`MIMO`]
    pub stlpcov: usize,
    pub riadkov: usize,
    bunky: Vec<u8>,
    /// farba kraja (0–4, susedné kraje rôzne)
    farba_kraja: Vec<u8>,
}

/// Vzdialenosť dvoch bodov (šírka, dĺžka v stupňoch) po veľkej kružnici v km (haversine).
pub fn vzdialenost_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (f1, f2) = (a.0.to_radians(), b.0.to_radians());
    let (df, dl) = (f2 - f1, (b.1 - a.1).to_radians());
    let h = (df / 2.0).sin().powi(2) + f1.cos() * f2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * POLOMER_KM * h.sqrt().min(1.0).asin()
}

impl Mapa {
    /// Mapa krajiny zo zoznamu obcí (`krajina<TAB>kraj<TAB>obec<TAB>šírka<TAB>dĺžka`, `#` = poznámka);
    /// `None`, ak krajina v zozname nie je.
    pub fn zo_zoznamu(t: &str, krajina: Krajina) -> Option<Mapa> {
        let mut kraje: Vec<String> = Vec::new();
        let mut obce = Vec::new();
        for r in t.lines().filter(|r| !r.starts_with('#')) {
            let p: Vec<&str> = r.split('\t').collect();
            let [k, kraj, meno, s, d] = p[..] else { continue };
            if k != krajina.kod() {
                continue;
            }
            let (Ok(sirka), Ok(dlzka)) = (s.trim().parse::<f64>(), d.trim().parse::<f64>()) else { continue };
            let i = match kraje.iter().position(|x| x == kraj) {
                Some(i) => i,
                None if kraje.len() < usize::from(MIMO) => {
                    kraje.push(kraj.to_string());
                    kraje.len() - 1
                }
                None => continue,
            };
            obce.push(Obec { meno: meno.to_string(), kraj: i as u8, sirka, dlzka });
        }
        if obce.is_empty() {
            return None;
        }
        let (mut mesta, mut krajske) = (Vec::new(), Vec::new());
        for m in krajina.mesta() {
            let (krajske_m, m) = match m.strip_prefix('*') {
                Some(m) => (true, m),
                None => (false, *m),
            };
            let (meno, kraj) = m.split_once('|').map_or((m, None), |(a, b)| (a, Some(b)));
            if let Some(i) = obce
                .iter()
                .position(|o| o.meno == meno && kraj.is_none_or(|k| kraje[usize::from(o.kraj)] == k))
            {
                mesta.push(i);
                if krajske_m {
                    krajske.push(i);
                }
            }
        }
        let mut m = Mapa {
            krajina,
            kraje,
            obce,
            mesta,
            krajske,
            sever: 0.0,
            zapad: 0.0,
            krok_s: KROK_MRIEZKY,
            krok_d: KROK_MRIEZKY,
            stlpcov: 0,
            riadkov: 0,
            bunky: Vec::new(),
            farba_kraja: Vec::new(),
        };
        m.postav_mriezku();
        Some(m)
    }

    /// Mriežka krajov z bodov obcí (vysvetlenie v hlavičke modulu).
    fn postav_mriezku(&mut self) {
        let uzol = |x: f64| (x * 10.0).round() as i32;
        let (s0, s1) = self
            .obce
            .iter()
            .fold((i32::MAX, i32::MIN), |(a, b), o| (a.min(uzol(o.sirka)), b.max(uzol(o.sirka))));
        let (d0, d1) = self
            .obce
            .iter()
            .fold((i32::MAX, i32::MIN), |(a, b), o| (a.min(uzol(o.dlzka)), b.max(uzol(o.dlzka))));
        let (ns, nd) = ((s1 - s0 + 1) as usize, (d1 - d0 + 1) as usize);
        let nk = self.kraje.len();
        // počty obcí kraja v uzle a v celom kraji
        let mut pocty = vec![0u32; ns * nd * nk];
        let mut spolu = vec![0u32; nk];
        for o in &self.obce {
            let i = ((uzol(o.sirka) - s0) as usize * nd + (uzol(o.dlzka) - d0) as usize) * nk
                + usize::from(o.kraj);
            pocty[i] += 1;
            spolu[usize::from(o.kraj)] += 1;
        }
        let uzly: Vec<u8> = (0..ns * nd)
            .map(|u| {
                let mut naj = (MIMO, 0.0f64);
                for k in 0..nk {
                    let p = pocty[u * nk + k];
                    if p > 0 {
                        let podiel = f64::from(p) / f64::from(spolu[k].max(1));
                        if naj.0 == MIMO || podiel > naj.1 {
                            naj = (k as u8, podiel);
                        }
                    }
                }
                naj.0
            })
            .collect();
        let okraj = DOSAH + 0.03;
        let (juh, sever) = (f64::from(s0) / 10.0 - okraj, f64::from(s1) / 10.0 + okraj);
        let kos = ((juh + sever) / 2.0).to_radians().cos();
        let (zapad, vychod) = (f64::from(d0) / 10.0 - okraj / kos, f64::from(d1) / 10.0 + okraj / kos);
        let (krok_s, krok_d) = (KROK_MRIEZKY, KROK_MRIEZKY / kos);
        let stlpcov = ((vychod - zapad) / krok_d).ceil() as usize;
        let riadkov = ((sever - juh) / krok_s).ceil() as usize;
        let mut bunky = vec![MIMO; stlpcov * riadkov];
        let dosah2 = DOSAH * DOSAH;
        for r in 0..riadkov {
            let s = sever - (r as f64 + 0.5) * krok_s;
            for c in 0..stlpcov {
                let d = zapad + (c as f64 + 0.5) * krok_d;
                let (us, ud) = (uzol(s), uzol(d));
                let mut naj = (MIMO, dosah2);
                for a in us - 1..=us + 1 {
                    for b in ud - 1..=ud + 1 {
                        if a < s0 || a > s1 || b < d0 || b > d1 {
                            continue;
                        }
                        let k = uzly[(a - s0) as usize * nd + (b - d0) as usize];
                        if k == MIMO {
                            continue;
                        }
                        let (ds, dd) = (s - f64::from(a) / 10.0, (d - f64::from(b) / 10.0) * kos);
                        let v = ds * ds + dd * dd;
                        if v <= naj.1 {
                            naj = (k, v);
                        }
                    }
                }
                bunky[r * stlpcov + c] = naj.0;
            }
        }
        vypln_diery(&mut bunky, stlpcov, riadkov);
        self.farba_kraja = farby_krajov(&bunky, stlpcov, riadkov, nk);
        (self.sever, self.zapad, self.krok_s, self.krok_d) = (sever, zapad, krok_s, krok_d);
        (self.stlpcov, self.riadkov, self.bunky) = (stlpcov, riadkov, bunky);
    }

    /// Kraj na mieste (šírka, dĺžka), `None` mimo krajiny.
    pub fn kraj_na(&self, s: f64, d: f64) -> Option<u8> {
        let (r, c) = ((self.sever - s) / self.krok_s, (d - self.zapad) / self.krok_d);
        if r < 0.0 || c < 0.0 {
            return None;
        }
        let (r, c) = (r as usize, c as usize);
        if r >= self.riadkov || c >= self.stlpcov {
            return None;
        }
        Some(self.bunky[r * self.stlpcov + c]).filter(|&k| k != MIMO)
    }

    /// Stred mriežky (šírka, dĺžka).
    pub fn stred(&self) -> (f64, f64) {
        (
            self.sever - self.riadkov as f64 * self.krok_s / 2.0,
            self.zapad + self.stlpcov as f64 * self.krok_d / 2.0,
        )
    }

    /// Hranice mriežky (sever, západ, juh, východ).
    fn hranice(&self) -> (f64, f64, f64, f64) {
        (
            self.sever,
            self.zapad,
            self.sever - self.riadkov as f64 * self.krok_s,
            self.zapad + self.stlpcov as f64 * self.krok_d,
        )
    }
}

/// Bunky [`MIMO`], ku ktorým sa od okraja mriežky nedá dostať cez [`MIMO`], sú diery vnútri krajiny – dostanú kraj
/// suseda (rozširovanie po vrstvách).
fn vypln_diery(b: &mut [u8], w: usize, h: usize) {
    let susedia = |i: usize| {
        let (r, c) = (i / w, i % w);
        [
            (r > 0).then(|| i - w),
            (r + 1 < h).then(|| i + w),
            (c > 0).then(|| i - 1),
            (c + 1 < w).then(|| i + 1),
        ]
        .into_iter()
        .flatten()
    };
    let mut vonku = vec![false; b.len()];
    let mut rad: std::collections::VecDeque<usize> = (0..b.len())
        .filter(|&i| {
            let (r, c) = (i / w, i % w);
            (r == 0 || c == 0 || r + 1 == h || c + 1 == w) && b[i] == MIMO
        })
        .collect();
    for &i in &rad {
        vonku[i] = true;
    }
    while let Some(i) = rad.pop_front() {
        for j in susedia(i) {
            if !vonku[j] && b[j] == MIMO {
                vonku[j] = true;
                rad.push_back(j);
            }
        }
    }
    // diery: rozširovanie od priradených buniek
    let mut rad: std::collections::VecDeque<usize> =
        (0..b.len()).filter(|&i| b[i] != MIMO && susedia(i).any(|j| b[j] == MIMO && !vonku[j])).collect();
    while let Some(i) = rad.pop_front() {
        let k = b[i];
        for j in susedia(i) {
            if b[j] == MIMO && !vonku[j] {
                b[j] = k;
                rad.push_back(j);
            }
        }
    }
}

/// Farby krajov 0–4 (pažravé farbenie grafu susedstva – susedné kraje majú rôznu farbu).
fn farby_krajov(b: &[u8], w: usize, h: usize, nk: usize) -> Vec<u8> {
    let mut sused = vec![false; nk * nk];
    for r in 0..h {
        for c in 0..w {
            let a = b[r * w + c];
            for (rr, cc) in [(r, c + 1), (r + 1, c)] {
                if rr < h && cc < w {
                    let z = b[rr * w + cc];
                    if a != MIMO && z != MIMO && a != z {
                        sused[usize::from(a) * nk + usize::from(z)] = true;
                        sused[usize::from(z) * nk + usize::from(a)] = true;
                    }
                }
            }
        }
    }
    let mut f = vec![u8::MAX; nk];
    for k in 0..nk {
        f[k] = (0..5u8).find(|&x| (0..nk).all(|z| !sused[k * nk + z] || f[z] != x)).unwrap_or((k % 5) as u8);
    }
    f
}

/// Odtiene krajov (miešané s pozadím – tlmené, text nad nimi ostáva čitateľný).
const ODTIENE: [Farba; 5] = [0x4F9A6E, 0x5E7FB8, 0xB59A5A, 0x9A6AA0, 0xB8665A];

/// Úloha: obec a čo hráč urobil.
#[derive(Clone, Debug, PartialEq)]
struct Pokus {
    obec: usize,
    /// kam hráč ukázal (šírka, dĺžka)
    kam: (f64, f64),
    km: f64,
    body: u64,
    spravne: bool,
}

/// Pripravený obraz mapy pre rozmer a farby.
#[derive(Clone, Debug)]
struct ObrazMapy {
    kluc: (usize, usize, usize, Farba, Farba),
    body: Vec<Farba>,
}

/// Hra Kde leží obec?
#[derive(Clone, Debug)]
pub struct KdeLeziObec {
    stupnica: StupnicaTv,
    ramec: Ramec,
    profil: Profil,
    volba_casu: VolbaCasu,
    semienko: u64,
    mapy: Vec<Mapa>,
    /// index mapy v `mapy`
    mapa: usize,
    ulohy: Vec<usize>,
    poradie: usize,
    /// zameriavač (šírka, dĺžka)
    zameriavac: (f64, f64),
    krok_km: f64,
    /// posledný smer na osi (−1, 0, 1) a koľkokrát za sebou
    smer_s: (i8, u8),
    smer_d: (i8, u8),
    pokus: Option<Pokus>,
    skore: Skore,
    km_spolu: f64,
    casovac: Casovac,
    obraz: RefCell<Option<ObrazMapy>>,
}

impl KdeLeziObec {
    /// Hra zo zoznamu obcí; mapa podľa jazyka (čeština → Česko), na úvode sa dá zmeniť.
    pub fn nova(
        st: StupnicaTv,
        obce: &str,
        profil: Profil,
        semienko: u64,
        volba_casu: VolbaCasu,
        j: Jazyk,
    ) -> KdeLeziObec {
        let mapy: Vec<Mapa> = Krajina::VSETKY.into_iter().filter_map(|k| Mapa::zo_zoznamu(obce, k)).collect();
        let chcena = if j == Jazyk::Cs { Krajina::Cesko } else { Krajina::Slovensko };
        let mapa = mapy.iter().position(|m| m.krajina == chcena).unwrap_or(0);
        let mut h = KdeLeziObec {
            stupnica: st,
            ramec: Ramec::novy(st),
            profil,
            volba_casu,
            semienko,
            mapy,
            mapa,
            ulohy: Vec::new(),
            poradie: 0,
            zameriavac: (0.0, 0.0),
            krok_km: 0.0,
            smer_s: (0, 0),
            smer_d: (0, 0),
            pokus: None,
            skore: Skore::default(),
            km_spolu: 0.0,
            casovac: Casovac::novy(cas_kola_ms(profil), volba_casu, false),
            obraz: RefCell::new(None),
        };
        h.vyber_ulohy();
        h
    }

    pub fn faza(&self) -> Faza {
        self.ramec.faza()
    }

    pub fn skore(&self) -> &Skore {
        &self.skore
    }

    pub fn mapa(&self) -> Option<&Mapa> {
        self.mapy.get(self.mapa)
    }

    pub fn zameriavac(&self) -> (f64, f64) {
        self.zameriavac
    }

    pub fn krok_km(&self) -> f64 {
        self.krok_km
    }

    /// Obec aktuálnej úlohy.
    pub fn obec(&self) -> Option<&Obec> {
        let m = self.mapa()?;
        m.obce.get(*self.ulohy.get(self.poradie)?)
    }

    /// (poradie úlohy od 0, počet úloh)
    pub fn pozicia(&self) -> (usize, usize) {
        (self.poradie, self.ulohy.len())
    }

    pub fn potrebuje_tiky(&self) -> bool {
        self.ramec.faza() == Faza::Kolo && !self.ramec.v_pauze() && self.casovac.bezi()
    }

    /// Nový výber obcí (bez opakovania) podľa profilu.
    fn vyber_ulohy(&mut self) {
        let Some(m) = self.mapy.get(self.mapa) else {
            self.ulohy.clear();
            return;
        };
        let mut kandidati: Vec<usize> = match self.profil {
            Profil::PokojneTempo => m.krajske.clone(),
            Profil::Zaklad | Profil::Pokrocile => m.mesta.clone(),
            Profil::Expert => (0..m.obce.len()).collect(),
        };
        if kandidati.is_empty() {
            kandidati = (0..m.obce.len()).collect();
        }
        let mut n = Nahoda::nova(self.semienko ^ (self.mapa as u64) << 40);
        for i in (1..kandidati.len()).rev() {
            let j = (n.dalsie() % (i as u64 + 1)) as usize;
            kandidati.swap(i, j);
        }
        kandidati.truncate(ULOH);
        self.ulohy = kandidati;
        self.poradie = 0;
    }

    fn krok_na_zaciatku(&self) -> f64 {
        if self.profil == Profil::PokojneTempo { 30.0 } else { 25.0 }
    }

    fn nove_kolo(&mut self) {
        self.zameriavac = self.mapa().map_or((0.0, 0.0), Mapa::stred);
        self.krok_km = self.krok_na_zaciatku();
        self.smer_s = (0, 0);
        self.smer_d = (0, 0);
        self.pokus = None;
        self.casovac = Casovac::novy(cas_kola_ms(self.profil), self.volba_casu, self.profil.cas_povoleny());
        self.ramec.nastav_fazu(Faza::Kolo);
    }

    /// Posun zameriavača o krok; návrat opačným smerom krok zmenší, tri kroky tým istým smerom ho zväčšia.
    fn posun(&mut self, ds: i8, dd: i8) {
        let zaciatok = self.krok_na_zaciatku();
        let os = if ds != 0 { &mut self.smer_s } else { &mut self.smer_d };
        let smer = if ds != 0 { ds } else { dd };
        if os.0 == -smer {
            self.krok_km = (self.krok_km / 2.0).max(NAJMENSI_KROK_KM);
            *os = (smer, 1);
        } else if os.0 == smer {
            os.1 = os.1.saturating_add(1);
            if os.1 >= 3 {
                self.krok_km = (self.krok_km * 2.0).min(zaciatok);
                os.1 = 0;
            }
        } else {
            *os = (smer, 1);
        }
        let Some(m) = self.mapy.get(self.mapa) else { return };
        let (sever, zapad, juh, vychod) = m.hranice();
        let (s, d) = self.zameriavac;
        let km_na_stupen = std::f64::consts::PI * POLOMER_KM / 180.0;
        let s2 = (s + f64::from(ds) * self.krok_km / km_na_stupen).clamp(juh, sever);
        let d2 =
            (d + f64::from(dd) * self.krok_km / (km_na_stupen * s.to_radians().cos())).clamp(zapad, vychod);
        self.zameriavac = (s2, d2);
    }

    /// Vyhodnotí úlohu na mieste zameriavača.
    fn vyhodnot(&mut self, o: &mut OdozvaKvizu) {
        let Some(m) = self.mapy.get(self.mapa) else { return };
        let Some(&i) = self.ulohy.get(self.poradie) else { return };
        let obec = &m.obce[i];
        let km = vzdialenost_km(self.zameriavac, (obec.sirka, obec.dlzka));
        let (spravne, body) = match self.profil {
            Profil::PokojneTempo => {
                let ok = m.kraj_na(self.zameriavac.0, self.zameriavac.1) == Some(obec.kraj) || km <= 15.0;
                (ok, if ok { 100 } else { 0 })
            }
            p => {
                let hranica = hranica_km(p);
                (km <= hranica, body_za_vzdialenost(km, hranica))
            }
        };
        let pridane = if spravne {
            o.zvuk = Some(ZvukKvizu::Spravne);
            self.skore.spravne(body, self.profil)
        } else {
            o.zvuk = Some(ZvukKvizu::Nespravne);
            self.skore.nespravne();
            // čiastočné body aj za odhad mimo hranice (bez série, nikdy mínus)
            self.skore.body += body;
            body
        };
        self.km_spolu += km;
        self.pokus = Some(Pokus { obec: i, kam: self.zameriavac, km, body: pridane, spravne });
        self.casovac.pauza(true);
        self.ramec.nastav_fazu(Faza::Vyhodnotenie);
        o.prekreslit = true;
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        match self.ramec.kluc(k, j) {
            Odozva::Skonci => o.odchod = true,
            Odozva::Pauza => {
                self.casovac.pauza(true);
                o.prekreslit = true;
            }
            Odozva::Pokracuj => {
                if self.ramec.faza() == Faza::Kolo {
                    self.casovac.pauza(false);
                }
                o.prekreslit = true;
            }
            Odozva::Pohyb => o.prekreslit = true,
            Odozva::Nic => {}
            Odozva::Hra(k) => match (self.ramec.faza(), k) {
                (Faza::Uvod, Kluc::Vlavo | Kluc::Vpravo) if self.mapy.len() > 1 => {
                    self.mapa = (self.mapa + 1) % self.mapy.len();
                    self.vyber_ulohy();
                    o.prekreslit = true;
                }
                (Faza::Uvod, Kluc::Ok) if !self.ulohy.is_empty() => {
                    self.nove_kolo();
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Hore) => {
                    self.posun(1, 0);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Dole) => {
                    self.posun(-1, 0);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Vlavo) => {
                    self.posun(0, -1);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Vpravo) => {
                    self.posun(0, 1);
                    o.prekreslit = true;
                }
                (Faza::Kolo, Kluc::Ok) => self.vyhodnot(&mut o),
                (Faza::Vyhodnotenie, Kluc::Ok) => {
                    self.poradie += 1;
                    if self.poradie >= self.ulohy.len() {
                        self.ramec.nastav_fazu(Faza::Vysledok);
                        o.zvuk = Some(ZvukKvizu::Koniec);
                    } else {
                        self.nove_kolo();
                    }
                    o.prekreslit = true;
                }
                (Faza::Vysledok, Kluc::Ok) => {
                    self.semienko = self.semienko.wrapping_add(1);
                    self.vyber_ulohy();
                    self.skore = Skore::default();
                    self.km_spolu = 0.0;
                    self.nove_kolo();
                    o.prekreslit = true;
                }
                _ => {}
            },
        }
        o
    }

    /// Tik času kola: po vypršaní sa vyhodnotí miesto, kde zameriavač práve je.
    pub fn tik(&mut self, ms: u32) -> OdozvaKvizu {
        let mut o = OdozvaKvizu::default();
        if !self.potrebuje_tiky() {
            return o;
        }
        match self.casovac.tik(ms) {
            Tik::Nic => {}
            Tik::Pruh => o.prekreslit = true,
            Tik::Koniec => self.vyhodnot(&mut o),
        }
        o
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.ramec.kresli_pauzu(v, mierka)
    }

    /// Nakreslí obrazovku (pauzu zvlášť – [`Self::kresli_pauzu`]).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let w = st.sirka_plochy;
        let pozadie = zmiesaj(0x000000, t.okolie, 120);
        let mut k = Kreslic::novy(w, H, mierka, pozadie);
        let text = zmiesaj(pozadie, 0xFFFFFF, 225);
        let druhy = zmiesaj(pozadie, 0xFFFFFF, 160);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let zakladna = |y: f32, rez: Rez| y + HORE * rez.velkost;
        let faza = self.ramec.faza();
        let z_napovedy = H - st.okraj_y() + DOLE * st.popis.velkost;
        let napoveda_kluc = match faza {
            Faza::Uvod => "hry.mapa.napoveda_uvod",
            Faza::Kolo => "hry.mapa.napoveda_kolo",
            Faza::Vyhodnotenie => "hry.kviz.napoveda_vyhodnotenie",
            Faza::Vysledok => "hry.kviz.napoveda_vysledok",
        };
        let napoveda = skrat(&k, texty::text(j, napoveda_kluc), sirka, st.popis);
        k.text_v_strede(&napoveda, x, sirka, z_napovedy, st.popis, druhy);
        let mut dole = z_napovedy - HORE * st.popis.velkost - r(24.0);
        let Some(m) = self.mapa() else { return k };
        let krajina = texty::text(j, m.krajina.kluc_textu());
        // hlavička: názov hry, vpravo poradie a body (na úvode profil a mapa)
        let mut y = st.okraj_y();
        let (i, n) = self.pozicia();
        let vpravo = match faza {
            Faza::Kolo | Faza::Vyhodnotenie => format!(
                "{} / {n} · {}",
                (i + 1).min(n),
                texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string())
            ),
            _ => format!("{} · {krajina}", texty::text(j, self.profil.kluc_textu())),
        };
        let w_vpravo = k.sirka(&vpravo, st.popis) + r(32.0);
        let nazov = skrat(&k, texty::text(j, "hry.mapa.nazov"), sirka - w_vpravo, st.text);
        k.text(&nazov, x, zakladna(y, st.text), st.text, text);
        k.text_vpravo(&vpravo, x + sirka, zakladna(y, st.text), st.popis, druhy);
        y += rozstup_riadkov(st.text) + r(16.0);
        if matches!(faza, Faza::Kolo | Faza::Vyhodnotenie) && self.casovac.ma_cas() {
            let hp = r(8.0);
            k.obdlznik(x, y, sirka, hp, hp / 2.0, zmiesaj(pozadie, 0xFFFFFF, 40));
            let wz = sirka * self.casovac.zvysok();
            if wz > 0.5 {
                k.obdlznik(x, y, wz, hp, hp / 2.0, zmiesaj(pozadie, t.akcent_v_texte, 170));
            }
        }
        y += r(24.0);
        match faza {
            Faza::Uvod => {
                let pravidla = if self.profil == Profil::PokojneTempo {
                    "hry.mapa.pravidla_kraj"
                } else {
                    "hry.mapa.pravidla"
                };
                for riadok in zalom(&k, texty::text(j, pravidla), sirka, st.text).into_iter().take(4) {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    k.text(&riadok, x, zakladna(y, st.text), st.text, text);
                    y += rozstup_riadkov(st.text);
                }
                let riadok = texty::text(j, "hry.mapa.mapa").replace("{krajina}", krajina);
                if y + rozstup_riadkov(st.text) <= dole {
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, zmiesaj(pozadie, t.akcent_v_texte, 230));
                    y += rozstup_riadkov(st.text) + r(16.0);
                }
                self.kresli_mapu(&mut k, v, m, (x, y, sirka, dole - y), mierka, pozadie, None);
            }
            Faza::Kolo => {
                if let Some(o) = self.obec() {
                    let otazka = texty::text(j, "hry.mapa.otazka").replace("{obec}", &o.meno);
                    let s = skrat(&k, &otazka, sirka, st.nadpis);
                    k.text(&s, x, zakladna(y, st.nadpis), st.nadpis, text);
                    y += rozstup_riadkov(st.nadpis) + r(16.0);
                }
                if matches!(self.profil, Profil::PokojneTempo | Profil::Zaklad) {
                    let (s, d) = self.zameriavac;
                    let kraj = match m.kraj_na(s, d) {
                        Some(kr) => m.kraje[usize::from(kr)].as_str(),
                        None => texty::text(j, "hry.mapa.mimo"),
                    };
                    let riadok = texty::text(j, "hry.mapa.zameriavac").replace("{kraj}", kraj);
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text_v_strede(&s, x, sirka, dole + DOLE * st.text.velkost, st.text, text);
                    dole -= rozstup_riadkov(st.text) + r(8.0);
                }
                self.kresli_mapu(&mut k, v, m, (x, y, sirka, dole - y), mierka, pozadie, Some(false));
            }
            Faza::Vyhodnotenie => {
                if let Some(p) = &self.pokus {
                    let o = &m.obce[p.obec];
                    let riadok1 = format!("{} – {}", o.meno, m.kraje[usize::from(o.kraj)]);
                    let s = skrat(&k, &riadok1, sirka, st.nadpis);
                    k.text(&s, x, zakladna(y, st.nadpis), st.nadpis, text);
                    y += rozstup_riadkov(st.nadpis) + r(8.0);
                    let riadok2 = if self.profil == Profil::PokojneTempo {
                        texty::text(j, if p.spravne { "hry.mapa.spravny_kraj" } else { "hry.mapa.iny_kraj" })
                            .to_string()
                    } else {
                        texty::text(j, "hry.mapa.vzdialenost")
                            .replace("{km}", &format!("{:.0}", p.km))
                            .replace("{body}", &p.body.to_string())
                    };
                    let znak = if p.spravne { "✓ " } else { "" };
                    let s = skrat(&k, &format!("{znak}{riadok2}"), sirka, st.text);
                    let f = if p.spravne { zmiesaj(pozadie, t.uspech, 235) } else { druhy };
                    k.text(&s, x, zakladna(y, st.text), st.text, f);
                    y += rozstup_riadkov(st.text) + r(16.0);
                }
                self.kresli_mapu(&mut k, v, m, (x, y, sirka, dole - y), mierka, pozadie, Some(true));
            }
            Faza::Vysledok => {
                let hv = self.skore.hviezdicky();
                let pochvala = texty::text(
                    j,
                    ["hry.kviz.pochvala0", "hry.kviz.pochvala1", "hry.kviz.pochvala2", "hry.kviz.pochvala3"]
                        [usize::from(hv.min(3))],
                );
                let p = skrat(&k, pochvala, sirka, st.nadpis);
                k.text(&p, x, zakladna(y, st.nadpis), st.nadpis, text);
                y += rozstup_riadkov(st.nadpis) + r(16.0);
                let mut riadky = vec![
                    texty::text(j, "hry.kviz.spravne")
                        .replace("{n}", &self.skore.spravne.to_string())
                        .replace("{spolu}", &n.to_string()),
                    texty::text(j, "hry.kviz.body").replace("{body}", &self.skore.body.to_string()),
                ];
                if self.profil != Profil::PokojneTempo && n > 0 {
                    riadky.push(
                        texty::text(j, "hry.mapa.priemer")
                            .replace("{km}", &format!("{:.0}", self.km_spolu / n as f64)),
                    );
                }
                for riadok in riadky {
                    if y + rozstup_riadkov(st.text) > dole {
                        break;
                    }
                    let s = skrat(&k, &riadok, sirka, st.text);
                    k.text(&s, x, zakladna(y, st.text), st.text, druhy);
                    y += rozstup_riadkov(st.text);
                }
                let rr = r(28.0);
                if y + 2.5 * rr < dole {
                    for s in 0..3u8 {
                        let f = if s < hv { t.hviezda } else { zmiesaj(pozadie, 0xFFFFFF, 50) };
                        super::klaviatura::kresli_tvar(
                            &mut k,
                            super::klaviatura::Tvar::Hviezda,
                            x + rr * 1.3 + f32::from(s) * rr * 3.0,
                            y + rr * 1.3,
                            rr,
                            f,
                        );
                    }
                }
            }
        }
        k
    }

    /// Mapa v obdĺžniku (x, y, šírka, výška – logické body), pomer strán zachovaný, v strede. `ukazovat`:
    /// `None` = len mapa, `Some(false)` = so zameriavačom, `Some(true)` = vyhodnotenie (správne miesto ✓,
    /// zameriavač a spojnica).
    #[allow(clippy::too_many_arguments)]
    fn kresli_mapu(
        &self,
        k: &mut Kreslic,
        v: &Vzhlad,
        m: &Mapa,
        obl: (f32, f32, f32, f32),
        mierka: f32,
        pozadie: Farba,
        ukazovat: Option<bool>,
    ) {
        let (ox, oy, ow, oh) = obl;
        if ow < 8.0 || oh < 8.0 || m.stlpcov == 0 || m.riadkov == 0 {
            return;
        }
        let t = v.tema;
        // bunky sú štvorcové; rozmer v obrazových bodoch zariadenia
        let s = (ow / m.stlpcov as f32).min(oh / m.riadkov as f32);
        let iw = ((m.stlpcov as f32 * s * mierka).round() as usize).max(1);
        let ih = ((m.riadkov as f32 * s * mierka).round() as usize).max(1);
        let (lw, lh) = (iw as f32 / mierka, ih as f32 / mierka);
        let lx = ((ox + (ow - lw) / 2.0) * mierka).round() / mierka;
        let ly = ((oy + (oh - lh) / 2.0) * mierka).round() / mierka;
        let hranica = zmiesaj(pozadie, 0xFFFFFF, 190);
        let kluc = (self.mapa, iw, ih, pozadie, hranica);
        {
            let mut c = self.obraz.borrow_mut();
            if c.as_ref().is_none_or(|o| o.kluc != kluc) {
                let hrubka = (self.stupnica.rozmer(2.0) * mierka).round().max(1.0) as usize;
                *c = Some(ObrazMapy { kluc, body: obraz_mapy(m, iw, ih, hrubka, pozadie, hranica) });
            }
            if let Some(o) = c.as_ref() {
                k.obraz(&o.body, iw, ih, lx, ly, lw, lh, 0.0);
            }
        }
        let Some(vyhodnotenie) = ukazovat else { return };
        let (sever, zapad, juh, vychod) = m.hranice();
        let bod = |p: (f64, f64)| {
            (
                lx + ((p.1 - zapad) / (vychod - zapad)) as f32 * lw,
                ly + ((sever - p.0) / (sever - juh)) as f32 * lh,
            )
        };
        let r = |b: f32| self.stupnica.rozmer(b);
        let tmava = zmiesaj(0x000000, pozadie, 60);
        let (zx, zy) = bod(self.pokus.as_ref().map_or(self.zameriavac, |p| p.kam));
        if vyhodnotenie && let Some(p) = &self.pokus {
            let o = &m.obce[p.obec];
            let (sx, sy) = bod((o.sirka, o.dlzka));
            k.ciara((zx, zy), (sx, sy), r(6.0), tmava);
            k.ciara((zx, zy), (sx, sy), r(3.0), zmiesaj(pozadie, 0xFFFFFF, 220));
            let rr = r(18.0);
            k.kruh(sx, sy, rr + r(3.0), tmava);
            k.kruh(sx, sy, rr, t.uspech);
            let rez = self.stupnica.popis;
            let wz = k.sirka("✓", rez);
            k.text(
                "✓",
                sx - wz / 2.0,
                sy + rez.velkost * (HORE + DOLE) / 2.0 - DOLE * rez.velkost,
                rez,
                0x000000,
            );
        }
        // zameriavač: kríž s medzerou a stredový bod, tmavý lem pre kontrast nad každou farbou kraja
        let (dlzka, medzera) = (r(30.0), r(8.0));
        for (a, b) in [
            ((zx - dlzka, zy), (zx - medzera, zy)),
            ((zx + medzera, zy), (zx + dlzka, zy)),
            ((zx, zy - dlzka), (zx, zy - medzera)),
            ((zx, zy + medzera), (zx, zy + dlzka)),
        ] {
            k.ciara(a, b, r(8.0), tmava);
            k.ciara(a, b, r(4.0), t.zameranie);
        }
        k.kruh(zx, zy, r(5.0), tmava);
        k.kruh(zx, zy, r(3.0), t.zameranie);
    }
}

/// Obraz mapy `iw × ih` (body zariadenia): kraje tlmenými odtieňmi, hranice krajov tenko, obrys krajiny svetlo.
fn obraz_mapy(m: &Mapa, iw: usize, ih: usize, hrubka: usize, pozadie: Farba, hranica: Farba) -> Vec<Farba> {
    let stlpec: Vec<usize> = (0..iw).map(|i| ((i * m.stlpcov) / iw).min(m.stlpcov - 1)).collect();
    let riadok: Vec<usize> = (0..ih).map(|j| ((j * m.riadkov) / ih).min(m.riadkov - 1)).collect();
    let farby: Vec<Farba> = m
        .farba_kraja
        .iter()
        .map(|&f| zmiesaj(pozadie, ODTIENE[usize::from(f) % ODTIENE.len()], 105))
        .collect();
    let medzi_krajmi = zmiesaj(pozadie, 0xFFFFFF, 95);
    let bunka = |i: usize, j: usize| m.bunky[riadok[j] * m.stlpcov + stlpec[i]];
    let mut o = vec![pozadie; iw * ih];
    let b = hrubka.div_ceil(2).max(1);
    for j in 0..ih {
        for i in 0..iw {
            let v = bunka(i, j);
            let susedia = [
                bunka(i.saturating_sub(b), j),
                bunka((i + b).min(iw - 1), j),
                bunka(i, j.saturating_sub(b)),
                bunka(i, (j + b).min(ih - 1)),
            ];
            o[j * iw + i] = if v == MIMO {
                if susedia.iter().any(|&z| z != MIMO) { hranica } else { pozadie }
            } else if susedia.contains(&MIMO) {
                hranica
            } else if susedia.iter().any(|&z| z != v) {
                medzi_krajmi
            } else {
                farby.get(usize::from(v)).copied().unwrap_or(pozadie)
            };
        }
    }
    o
}

/// Normálny čas kola (ms) podľa profilu (Pokojné tempo bez času).
fn cas_kola_ms(p: Profil) -> u32 {
    match p {
        Profil::PokojneTempo | Profil::Zaklad => 30_000,
        Profil::Pokrocile => 25_000,
        Profil::Expert => 20_000,
    }
}

/// Hranica „správne“ (km) podľa profilu.
fn hranica_km(p: Profil) -> f64 {
    match p {
        Profil::PokojneTempo | Profil::Zaklad => 40.0,
        Profil::Pokrocile => 25.0,
        Profil::Expert => 15.0,
    }
}

/// Body za vzdialenosť: 100 do polovice hranice, potom lineárne na 0 pri štvornásobku hranice.
fn body_za_vzdialenost(km: f64, hranica: f64) -> u64 {
    let (plne, nula) = (hranica / 2.0, hranica * 4.0);
    if km <= plne {
        100
    } else if km >= nula {
        0
    } else {
        (100.0 * (nula - km) / (nula - plne)).round() as u64
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    const OBCE: &str = include_str!("../../../sklenik/klic/data/obce-sk-cz.tsv");

    fn st() -> StupnicaTv {
        StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne))
    }

    fn mapa(k: Krajina) -> Mapa {
        Mapa::zo_zoznamu(OBCE, k).expect("krajina v zozname")
    }

    #[test]
    fn haversine_a_body() {
        // Bratislava – Košice ≈ 313 km vzdušnou čiarou (súradnice zaokrúhlené ako v zozname: ±10 km)
        let d = vzdialenost_km((48.1, 17.1), (48.7, 21.3));
        assert!((300.0..330.0).contains(&d), "{d}");
        assert!(vzdialenost_km((49.0, 19.0), (49.0, 19.0)) < 1e-9);
        // 1° šírky ≈ 111,2 km
        assert!((vzdialenost_km((48.0, 18.0), (49.0, 18.0)) - 111.19).abs() < 0.1);
        assert_eq!(body_za_vzdialenost(0.0, 40.0), 100);
        assert_eq!(body_za_vzdialenost(20.0, 40.0), 100);
        assert_eq!(body_za_vzdialenost(160.0, 40.0), 0);
        let b = body_za_vzdialenost(90.0, 40.0);
        assert!(b > 0 && b < 100, "{b}");
    }

    #[test]
    fn mesta_a_kraje_zo_zoznamu() {
        let sk = mapa(Krajina::Slovensko);
        assert_eq!(sk.kraje.len(), 8);
        assert_eq!(sk.mesta.len(), MESTA_SK.len(), "každé okresné mesto je v zozname obcí");
        assert_eq!(sk.krajske.len(), 8);
        let cz = mapa(Krajina::Cesko);
        assert_eq!(cz.kraje.len(), 14);
        assert_eq!(cz.mesta.len(), MESTA_CZ.len());
        assert_eq!(cz.krajske.len(), 13, "Středočeský kraj má úrad v Prahe");
        // rovnaké mená: Benešov a Písek z pravého kraja
        let benesov = cz.mesta.iter().map(|&i| &cz.obce[i]).find(|o| o.meno == "Benešov").unwrap();
        assert_eq!(cz.kraje[usize::from(benesov.kraj)], "Středočeský kraj");
        let pisek = cz.mesta.iter().map(|&i| &cz.obce[i]).find(|o| o.meno == "Písek").unwrap();
        assert_eq!(cz.kraje[usize::from(pisek.kraj)], "Jihočeský kraj");
    }

    #[test]
    fn obrys_krajov_z_bodov_obci() {
        for k in Krajina::VSETKY {
            let m = mapa(k);
            // každé krajské mesto leží na mape vo svojom kraji (hranice sú približné, mestá sú ďaleko od nich)
            for &i in &m.krajske {
                let o = &m.obce[i];
                assert_eq!(m.kraj_na(o.sirka, o.dlzka), Some(o.kraj), "{k:?}: {}", o.meno);
            }
            // aspoň 95 % obcí leží na mape vo svojom kraji
            let dobre = m.obce.iter().filter(|o| m.kraj_na(o.sirka, o.dlzka) == Some(o.kraj)).count();
            assert!(dobre * 100 >= m.obce.len() * 95, "{k:?}: {dobre} z {}", m.obce.len());
            // každá obec je na mape (nie mimo krajiny)
            assert!(m.obce.iter().all(|o| m.kraj_na(o.sirka, o.dlzka).is_some()), "{k:?}");
            // rohy mriežky sú mimo krajiny, každý kraj má bunky, žiadna diera
            assert_eq!(m.bunky[0], MIMO);
            for kr in 0..m.kraje.len() as u8 {
                assert!(m.bunky.contains(&kr), "{k:?}: kraj {kr} bez buniek");
            }
            // susedné kraje majú rôznu farbu
            let w = m.stlpcov;
            for (i, &a) in m.bunky.iter().enumerate() {
                if let Some(&z) = m.bunky.get(i + 1).filter(|_| (i + 1) % w != 0)
                    && a != MIMO
                    && z != MIMO
                    && a != z
                {
                    assert_ne!(m.farba_kraja[usize::from(a)], m.farba_kraja[usize::from(z)], "{k:?}");
                }
            }
        }
        // Praha (jedna obec) má vlastnú plochu v Stredočeskom kraji
        let cz = mapa(Krajina::Cesko);
        let praha = cz.kraje.iter().position(|k| k == "Praha").unwrap() as u8;
        assert_eq!(cz.kraj_na(50.1, 14.4), Some(praha));
        // mimo krajiny: Viedeň, Krakov
        let sk = mapa(Krajina::Slovensko);
        assert_eq!(sk.kraj_na(48.2, 16.37), None);
        assert_eq!(sk.kraj_na(50.06, 19.94), None);
    }

    #[test]
    fn diery_sa_vyplnia_a_okolie_nie() {
        // 5 × 5: okolo MIMO, v strede kraj 0 s dierou
        let mut b = vec![MIMO; 25];
        for i in [6, 7, 8, 11, 13, 16, 17, 18] {
            b[i] = 0;
        }
        vypln_diery(&mut b, 5, 5);
        assert_eq!(b[12], 0, "diera vnútri");
        assert_eq!(b[0], MIMO);
        assert_eq!(b[24], MIMO);
    }

    fn hra(p: Profil, j: Jazyk) -> KdeLeziObec {
        KdeLeziObec::nova(st(), OBCE, p, 7, VolbaCasu::Normalny, j)
    }

    #[test]
    fn mapa_podla_jazyka_a_volba_na_uvode() {
        let mut h = hra(Profil::Zaklad, Jazyk::Cs);
        assert_eq!(h.mapa().unwrap().krajina, Krajina::Cesko);
        assert!(h.kluc(Kluc::Vpravo, Jazyk::Cs).prekreslit);
        assert_eq!(h.mapa().unwrap().krajina, Krajina::Slovensko);
        assert_eq!(hra(Profil::Zaklad, Jazyk::Sk).mapa().unwrap().krajina, Krajina::Slovensko);
        assert_eq!(hra(Profil::Zaklad, Jazyk::En).mapa().unwrap().krajina, Krajina::Slovensko);
    }

    #[test]
    fn vyber_uloh_podla_profilu() {
        let h = hra(Profil::PokojneTempo, Jazyk::Sk);
        let m = h.mapa().unwrap();
        assert_eq!(h.pozicia().1, 8, "krajské mestá SK");
        assert!(h.ulohy.iter().all(|i| m.krajske.contains(i)));
        let h = hra(Profil::Zaklad, Jazyk::Sk);
        assert_eq!(h.pozicia().1, ULOH);
        let mut u = h.ulohy.clone();
        u.sort_unstable();
        u.dedup();
        assert_eq!(u.len(), ULOH, "bez opakovania");
        assert!(h.ulohy.iter().all(|i| h.mapa().unwrap().mesta.contains(i)));
        let e = hra(Profil::Expert, Jazyk::Sk);
        assert_eq!(e.pozicia().1, ULOH);
        assert_ne!(
            hra(Profil::Zaklad, Jazyk::Sk).ulohy,
            KdeLeziObec::nova(st(), OBCE, Profil::Zaklad, 8, VolbaCasu::Normalny, Jazyk::Sk).ulohy
        );
    }

    /// Dovedie zameriavač šípkami čo najbližšie k cieľu (ako hráč: návrat zmenší krok).
    fn mier(h: &mut KdeLeziObec, ciel: (f64, f64)) {
        for _ in 0..200 {
            let (s, d) = h.zameriavac();
            let ds = (ciel.0 - s) * 111.2;
            let dd = (ciel.1 - d) * 111.2 * s.to_radians().cos();
            let k = if ds.abs() >= dd.abs() {
                if ds.abs() < 1.0 {
                    break;
                }
                if ds > 0.0 { Kluc::Hore } else { Kluc::Dole }
            } else {
                if dd.abs() < 1.0 {
                    break;
                }
                if dd > 0.0 { Kluc::Vpravo } else { Kluc::Vlavo }
            };
            h.kluc(k, Jazyk::Sk);
        }
    }

    #[test]
    fn kolo_zameriavac_body_a_vysledok() {
        let mut h = hra(Profil::Zaklad, Jazyk::Sk);
        assert!(!h.potrebuje_tiky());
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(h.faza(), Faza::Kolo);
        assert!(h.potrebuje_tiky(), "Základ má čas");
        assert_eq!(h.krok_km(), 25.0);
        // návrat opačným smerom zmenší krok, tri kroky tým istým smerom ho zväčšia
        let z = h.zameriavac();
        h.kluc(Kluc::Hore, Jazyk::Sk);
        assert!(h.zameriavac().0 > z.0);
        h.kluc(Kluc::Dole, Jazyk::Sk);
        assert_eq!(h.krok_km(), 12.5);
        h.kluc(Kluc::Dole, Jazyk::Sk);
        h.kluc(Kluc::Dole, Jazyk::Sk);
        assert_eq!(h.krok_km(), 25.0);
        // presne na obec → 100 bodov, správne
        let o = h.obec().unwrap().clone();
        mier(&mut h, (o.sirka, o.dlzka));
        let odozva = h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(odozva.zvuk, Some(ZvukKvizu::Spravne));
        assert_eq!(h.faza(), Faza::Vyhodnotenie);
        let p = h.pokus.clone().unwrap();
        assert!(p.km < 5.0, "{}", p.km);
        assert_eq!((p.body, p.spravne), (100, true));
        assert_eq!(h.skore().body, 100);
        // ostatné úlohy: vyprší čas na strede mapy → vyhodnotí sa miesto zameriavača
        while h.faza() != Faza::Vysledok {
            h.kluc(Kluc::Ok, Jazyk::Sk);
            if h.faza() == Faza::Kolo {
                let o = h.tik(cas_kola_ms(Profil::Zaklad) + 1);
                assert!(o.prekreslit);
                assert_eq!(h.faza(), Faza::Vyhodnotenie, "po čase vyhodnotenie");
            }
        }
        assert_eq!(h.skore().spravne + h.skore().nespravne, ULOH as u32);
        // znova: nové obce, skóre od nuly
        let stare = h.ulohy.clone();
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(h.faza(), Faza::Kolo);
        assert_eq!(h.skore().body, 0);
        assert_ne!(h.ulohy, stare);
    }

    #[test]
    fn pokojne_tempo_hodnoti_kraj_bez_casu() {
        let mut h = hra(Profil::PokojneTempo, Jazyk::Sk);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(!h.potrebuje_tiky(), "bez času");
        assert_eq!(h.krok_km(), 30.0);
        let o = h.obec().unwrap().clone();
        // do kraja, nie presne: 20 km od mesta, ale stále v jeho kraji
        mier(&mut h, (o.sirka, o.dlzka));
        let m = h.mapa().unwrap().clone();
        let mut kam = h.zameriavac();
        for (ds, dd) in [(0.18, 0.0), (-0.18, 0.0), (0.0, 0.27), (0.0, -0.27)] {
            if m.kraj_na(o.sirka + ds, o.dlzka + dd) == Some(o.kraj) {
                kam = (o.sirka + ds, o.dlzka + dd);
                break;
            }
        }
        h.zameriavac = kam;
        h.kluc(Kluc::Ok, Jazyk::Sk);
        let p = h.pokus.clone().unwrap();
        assert!(p.spravne, "správny kraj ({} km)", p.km);
        assert_eq!(p.body, 100);
        // iný kraj ďaleko → nesprávne, žiadne body
        h.kluc(Kluc::Ok, Jazyk::Sk);
        let o = h.obec().unwrap().clone();
        let daleko = m
            .krajske
            .iter()
            .map(|&i| &m.obce[i])
            .max_by(|a, b| {
                vzdialenost_km((a.sirka, a.dlzka), (o.sirka, o.dlzka))
                    .total_cmp(&vzdialenost_km((b.sirka, b.dlzka), (o.sirka, o.dlzka)))
            })
            .unwrap();
        h.zameriavac = (daleko.sirka, daleko.dlzka);
        let odozva = h.kluc(Kluc::Ok, Jazyk::Sk);
        assert_eq!(odozva.zvuk, Some(ZvukKvizu::Nespravne));
        assert_eq!(h.pokus.as_ref().unwrap().body, 0);
    }

    #[test]
    fn pauza_a_odchod() {
        let mut h = hra(Profil::Expert, Jazyk::Sk);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        assert!(h.kluc(Kluc::Spat, Jazyk::Sk).prekreslit);
        assert!(!h.potrebuje_tiky(), "pauza zastaví čas");
        let z = h.zameriavac();
        h.kluc(Kluc::Hore, Jazyk::Sk);
        assert_eq!(h.zameriavac(), z, "v pauze sa zameriavač nehýbe");
        // Späť v pauze = pokračovať (šípka v pauze už môže presunúť zameranie na Ukončiť – dialóg ide dookola, H)
        h.kluc(Kluc::Spat, Jazyk::Sk);
        assert!(h.potrebuje_tiky());
        assert!(h.kluc(Kluc::Domov, Jazyk::Sk).odchod);
    }

    #[test]
    fn kreslenie_vsetkych_faz_a_jazykov() {
        let tema = &orchidea_vzhlad::tema::NOC;
        for j in [Jazyk::Sk, Jazyk::Cs, Jazyk::En] {
            let v = Vzhlad { tema, pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne, jazyk: j };
            for p in Profil::VSETKY {
                let mut h = hra(p, j);
                for _ in 0..4 {
                    let k = h.kresli(&v, 0.5);
                    assert_eq!(k.p.sirka, (st().sirka_plochy * 0.5).round() as usize);
                    h.kluc(Kluc::Ok, j);
                }
                // obraz mapy sa pripraví raz pre rozmer
                assert!(h.obraz.borrow().is_some());
            }
        }
        // na mape sú obe farby: kraj aj obrys
        let mut h = hra(Profil::Zaklad, Jazyk::Sk);
        h.kluc(Kluc::Ok, Jazyk::Sk);
        let v = Vzhlad { tema, pozadie: orchidea_vzhlad::prvky_tv::PozadieDomova::Farebne, jazyk: Jazyk::Sk };
        h.kresli(&v, 0.5);
        let c = h.obraz.borrow();
        let o = c.as_ref().unwrap();
        let pozadie = o.kluc.3;
        let rozne: std::collections::BTreeSet<Farba> = o.body.iter().copied().collect();
        assert!(rozne.len() >= 5, "pozadie, obrys, hranice krajov a odtiene");
        assert!(o.body.contains(&pozadie) && o.body.contains(&o.kluc.4));
    }
}
