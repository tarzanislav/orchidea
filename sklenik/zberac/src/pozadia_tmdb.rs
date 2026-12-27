//! **H484 – zberač pozadí šetriča Filmy na serveri zberača** (vlastník 27. 12. 2026 17:31: „postupne zozbiera
//! obrázky pre šetrič, nech začne najnovšími a nech to zosynchronizuje do jedného adresára … u mňa v PC“). Protokol
//! a ZOZNAM.TXT v [`sklenik_korene::pozadia_tmdb`], zdroje a strážca tempa v [`crate::pozadia_zdroje`].
//!
//! - **Sťahuje len server zberača** ([`spusti`]); PC (zrkadlo) priečinok dostane synchronizáciou (len server → PC)
//!   a len upratuje, čo server zmazal ([`uprac_zrkadlo`]). **Zberač na server Kinovne (S3) nikdy nechodí** – tituly
//!   berie z uloženej knižnice S3, ktorú mu nahrala krabička (`_kniznica-s3`, H460), a TMDB id z pamäte označení
//!   (`_krajiny\OZNACENIA-S3.TXT`, H252).
//! - **Poradie: najnovšie najprv** ([`zorad`]) – rok vydania zostupne, pri rovnosti poradie pridania do knižnice;
//!   bez roka na koniec. Jedno pozadie na titul, dve pre [`NAJNOVSICH_S_DVOMI`] najnovších.
//! - **Šetrne** – tempo a ústupy zdroja ([`crate::pozadia_zdroje::Strazca`]), najviac jeden titul za
//!   [`TITUL_KAZDYCH`], len v pokoji (žiadna krabička nemerala ani neprehrávala 2 min), pod 70 °C a mimo okna
//!   domácnosti a meraní internetu (rozvrh H335 ako šetriče H240). Titul sa **nepýta znova skôr ako o
//!   [`ZNOVA_PO_DNOCH`] dní** (ani „nenašlo sa“) – pamäť pokusov `POKUSY.TXT` len pribúda.
//! - **Priečinok `MERANIA\_setric-pozadia\`:** `tmdb-<f|s>-<id>-<cesta>.jpg` (bez prekódovania) a ZOZNAM.TXT.
//!   **Výnimka z pravidla „v priečinku meraní sa nič nemaže“ – len pre obrázky tohto priečinka:** podmienky TMDB
//!   dovoľujú držať obsah najviac 6 mesiacov, preto sa obrázok starší ako 120 dní od stiahnutia zmaže (titul príde
//!   znova na rad) a pri plnom limite ([`LIMIT_GB`], nastavenie `pozadia_gb=`) idú preč obrázky **najstarších
//!   titulov** (nie najstarších stiahnutí). Nič iné v priečinku meraní sa nemaže – mazanie overí meno obrázka
//!   ([`sklenik_korene::pozadia_tmdb::je_meno_obrazka`]) a priečinok.
//! - **Súkromie:** názvy titulov len v ZOZNAM.TXT (súkromný priečinok domácnosti); do denníka a okna len počty
//!   a kódy odpovedí. Kľúč TMDB nikdy do denníka ani súboru.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sklenik_korene::krajiny::Druh;
use sklenik_korene::pozadia_tmdb as kp;

use crate::pozadia_zdroje::{self as pz, Smie, Strazca, Titul, Vysledok, ZdrojPozadi};

/// Predvolený limit priečinka (nastavenie `pozadia_gb=` v KLUCE-ZBERACA.TXT).
pub const LIMIT_GB: u64 = 10;
/// Toľko najnovších titulov dostane dve pozadia.
pub const NAJNOVSICH_S_DVOMI: usize = 200;
/// Titul sa znova nepýta skôr ako o toľko dní (ani „nenašlo sa“).
pub const ZNOVA_PO_DNOCH: u32 = 30;
/// Najviac jeden titul za tento čas (spolu so strážcom zdroja).
pub const TITUL_KAZDYCH: Duration = Duration::from_secs(10);
/// Pamäť pokusov (len pribúda; synchronizuje sa na PC ako ostatné rastúce súbory).
pub const POKUSY: &str = "POKUSY.TXT";
/// Siroty (obrázok bez riadku v ZOZNAM.TXT) na PC sa mažú až po tomto čase (synchronizácia mohla doniesť obrázok
/// skôr ako nový zoznam).
const SIROTA_PO: Duration = Duration::from_secs(3600);
/// Plný disk (zápis zlyhal) – ďalší pokus o toľko.
const PO_CHYBE_ZAPISU: Duration = Duration::from_secs(6 * 3600);
/// Riadok so súhrnom do denníka najviac raz za toľko.
const SUHRN_KAZDYCH: Duration = Duration::from_secs(3600);

/// Priečinok pozadí v koreni meraní.
pub fn priecinok(koren: &Path) -> PathBuf {
    koren.join(kp::PRIECINOK_ZBERACA)
}

// ------------------------------------------------------------------------------------------------ katalóg

/// Tituly jednej uloženej knižnice S3 (súbor `_kniznica-s3\<kľúč>.txt` – riadok `OKS1`, hlavička knižnice, riadok
/// JSON v tvare servera; poradie bloku `kniznica` = najnovšie pridané prvé). Len filmy a seriály s názvom.
pub fn tituly_kniznice(kluc: &str, subor: &[u8]) -> Vec<Titul> {
    use lyra_s3::typy::DruhPolozky;
    let Some((_, obsah)) = sklenik_korene::kniznica_s3::subor_z_bajtov(subor) else { return Vec::new() };
    let Some(json) = obsah.split(|&b| b == b'\n').skip(1).find(|r| r.starts_with(b"{")) else {
        return Vec::new();
    };
    let Ok(d) = lyra_s3::typy::rozober_domov(json) else { return Vec::new() };
    let poradie: Vec<&String> = match d.bloky.iter().find(|b| b.id == "kniznica") {
        Some(b) => b.polozky.iter().collect(),
        None => d.polozky.keys().collect(),
    };
    poradie
        .into_iter()
        .filter_map(|id| d.polozky.get(id))
        .filter(|p| kp::platne_id(&p.id) && !p.nazov.trim().is_empty())
        .filter_map(|p| {
            let druh = match p.druh {
                DruhPolozky::Film => Druh::Film,
                DruhPolozky::Serial => Druh::Serial,
                _ => return None,
            };
            Some((p, druh))
        })
        .enumerate()
        .map(|(i, (p, druh))| Titul {
            kniznica: kluc.to_string(),
            id_s3: p.id.clone(),
            druh,
            nazov: p.nazov.clone(),
            povodny: p.povodny_nazov.clone().filter(|t| !t.trim().is_empty()),
            rok: p.rok,
            tmdb: p.oznacenia.tmdb.filter(|&t| t > 0),
            imdb: p.oznacenia.imdb.clone(),
            poradie: i,
        })
        .collect()
}

/// Pamäť označení S3 (H252) → (druh, id položky) → TMDB, IMDb. Kľúč servera v tom súbore je inak osolený ako kľúč
/// knižnice, preto sa páruje len **id položky a druh**; rôzne čísla pre to isté id (dva servery S3) = nepoužiť.
pub fn oznacenia(koren: &Path) -> HashMap<(Druh, String), (Option<u64>, Option<String>)> {
    use sklenik_korene::oznacenia_s3 as ko;
    let t = std::fs::read_to_string(koren.join(sklenik_korene::krajiny::PRIECINOK).join(ko::SUBOR))
        .unwrap_or_default();
    let mut m: HashMap<(Druh, String), (Option<u64>, Option<String>)> = HashMap::new();
    let mut sporne = HashSet::new();
    for (_, o) in t.lines().filter_map(ko::z_riadku_suboru) {
        let k = (o.druh, o.id.clone());
        let z = m.entry(k.clone()).or_insert((None, None));
        match (z.0, o.tmdb) {
            (Some(a), Some(b)) if a != b => {
                sporne.insert(k);
            }
            (None, b) => z.0 = b,
            _ => {}
        }
        if z.1.is_none() {
            z.1 = o.imdb;
        }
    }
    for k in sporne {
        m.remove(&k);
    }
    m
}

/// **Poradie zberu: najnovšie najprv** – rok zostupne (bez roka na koniec), pri rovnosti poradie pridania do
/// knižnice; rovnaký titul (druh a TMDB id) z dvoch knižníc len raz.
pub fn zorad(v: &mut Vec<Titul>) {
    v.sort_by(|a, b| b.rok.unwrap_or(0).cmp(&a.rok.unwrap_or(0)).then(a.poradie.cmp(&b.poradie)));
    let mut videne = HashSet::new();
    v.retain(|t| t.tmdb.is_none_or(|i| videne.insert((t.druh, i))));
}

/// Celý katalóg zberača: všetky uložené knižnice S3 + TMDB id z označení, zoradený ([`zorad`]).
pub fn katalog(koren: &Path) -> Vec<Titul> {
    let oz = oznacenia(koren);
    let mut v = Vec::new();
    let d = koren.join(sklenik_korene::kniznica_s3::PRIECINOK);
    for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
        let meno = e.file_name().to_string_lossy().into_owned();
        let Some(kluc) = meno.strip_suffix(sklenik_korene::kniznica_s3::PRIPONA) else { continue };
        if !sklenik_korene::kniznica_s3::platny_kluc(kluc) {
            continue;
        }
        if let Ok(b) = std::fs::read(e.path()) {
            v.extend(tituly_kniznice(kluc, &b));
        }
    }
    for t in &mut v {
        if let Some((tmdb, imdb)) = oz.get(&(t.druh, t.id_s3.clone())) {
            t.tmdb = t.tmdb.or(*tmdb);
            if t.imdb.is_none() {
                t.imdb = imdb.clone();
            }
        }
    }
    zorad(&mut v);
    v
}

// ------------------------------------------------------------------------------------------------ pokusy

/// Výsledok pokusu v `POKUSY.TXT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pokus {
    Ok,
    Nenaslo,
    BezPozadia,
    /// obrázky titulu zmazané pre limit miesta
    Miesto,
    /// len TMDB id z hľadania (titul sa nezamyká – ďalší pokus nehľadá znova)
    Hladane,
}

impl Pokus {
    fn text(self) -> &'static str {
        match self {
            Pokus::Ok => "ok",
            Pokus::Nenaslo => "nenaslo",
            Pokus::BezPozadia => "bez_pozadia",
            Pokus::Miesto => "miesto",
            Pokus::Hladane => "hladane",
        }
    }
    fn z_textu(t: &str) -> Option<Pokus> {
        [Pokus::Ok, Pokus::Nenaslo, Pokus::BezPozadia, Pokus::Miesto, Pokus::Hladane]
            .into_iter()
            .find(|p| p.text() == t)
    }
}

/// Pamäť pokusov: posledný konečný pokus a TMDB id titulu, dnešné počty titulov na zdroj.
#[derive(Debug, Default)]
pub struct Pokusy {
    tituly: HashMap<(Druh, String), (u32, Option<u64>)>,
    za_den: HashMap<(u32, String), u32>,
}

impl Pokusy {
    /// Riadok `dátum|zdroj|druh|id položky S3|tmdb|výsledok` (bez názvov).
    fn riadok(den: u32, zdroj: &str, t: &Titul, tmdb: Option<u64>, p: Pokus) -> String {
        format!(
            "{}|{zdroj}|{}|{}|{}|{}\r\n",
            sklenik_korene::krajiny::datum(den),
            t.druh.text(),
            t.id_s3,
            tmdb.map_or("-".into(), |i| i.to_string()),
            p.text()
        )
    }

    fn pridaj_riadok(&mut self, r: &str) {
        let p: Vec<&str> = r.trim().split('|').collect();
        if p.len() != 6 {
            return;
        }
        let (Some(den), Some(druh), Some(pokus)) =
            (sklenik_korene::krajiny::den_z_datumu(p[0]), Druh::z_textu(p[2]), Pokus::z_textu(p[5]))
        else {
            return;
        };
        let tmdb = p[4].parse::<u64>().ok().filter(|&i| i > 0);
        let z = self.tituly.entry((druh, p[3].to_string())).or_insert((0, None));
        z.1 = tmdb.or(z.1);
        if pokus != Pokus::Hladane {
            z.0 = z.0.max(den);
        }
        if matches!(pokus, Pokus::Ok | Pokus::Nenaslo | Pokus::BezPozadia) {
            *self.za_den.entry((den, p[1].to_string())).or_insert(0) += 1;
        }
    }

    pub fn z_textu(t: &str) -> Pokusy {
        let mut p = Pokusy::default();
        for r in t.lines() {
            p.pridaj_riadok(r);
        }
        p
    }

    /// Titul sa smie pýtať (posledný konečný pokus je starší ako [`ZNOVA_PO_DNOCH`]).
    pub fn smie(&self, t: &Titul, dnes: u32) -> bool {
        self.tituly.get(&(t.druh, t.id_s3.clone())).is_none_or(|z| z.0 == 0 || dnes >= z.0 + ZNOVA_PO_DNOCH)
    }

    pub fn tmdb(&self, t: &Titul) -> Option<u64> {
        self.tituly.get(&(t.druh, t.id_s3.clone())).and_then(|z| z.1)
    }

    pub fn dnes(&self, den: u32, zdroj: &str) -> u32 {
        self.za_den.get(&(den, zdroj.to_string())).copied().unwrap_or(0)
    }
}

// ------------------------------------------------------------------------------------------------ zber

/// Súhrn do denníka (len čísla).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Statistika {
    pub stiahnute: u32,
    pub nenaslo: u32,
    pub bez_pozadia: u32,
    pub zmazane_120: u32,
    pub zmazane_miesto: u32,
}

/// Výsledok kroku.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Krok {
    /// nič na práci (všetko hotové, limit dňa, bez kľúča)
    Nic,
    /// znova o
    Cakaj(Duration),
    /// titul spracovaný (riadok do denníka – len čísla)
    Hotovo(Option<String>),
}

/// Hodiny a spánok (v skúškach náhrada – bez skutočného čakania).
pub trait Hodiny {
    fn teraz(&mut self) -> Instant;
    fn spi(&mut self, d: Duration);
}

/// Skutočné hodiny.
pub struct Skutocne;

impl Hodiny for Skutocne {
    fn teraz(&mut self) -> Instant {
        Instant::now()
    }
    fn spi(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// **Zber pozadí** – priečinok, zoznam, pokusy a zdroje so strážcami.
pub struct Zber {
    pub dir: PathBuf,
    pub zoznam: Vec<kp::Zaznam>,
    pub pokusy: Pokusy,
    pub zdroje: Vec<(Box<dyn ZdrojPozadi + Send>, Strazca)>,
    pub limit_bajtov: u64,
    pub stat: Statistika,
    nacitany: bool,
    posledny_titul: Option<Instant>,
    chyba_zapisu_do: Option<Instant>,
}

/// Atomický zápis (dočasný súbor `.tmp` – synchronizácia ho vynechá – a premenovanie).
fn zapis_atomicky(p: &Path, d: &[u8]) -> std::io::Result<()> {
    let docasny = p.with_extension("tmp");
    let r = std::fs::File::create(&docasny)
        .and_then(|mut f| f.write_all(d).and_then(|_| f.sync_all()))
        .and_then(|_| std::fs::rename(&docasny, p));
    if r.is_err() {
        let _ = std::fs::remove_file(&docasny);
    }
    r
}

/// **Výnimka z „nič sa nemaže“ (TMDB, 6 mesiacov):** zmaže len obrázok s menom podľa [`kp::je_meno_obrazka`] priamo
/// v priečinku pozadí – nič iné.
fn zmaz_obrazok(dir: &Path, meno: &str) {
    if kp::je_meno_obrazka(meno) && dir.file_name().is_some_and(|n| n == kp::PRIECINOK_ZBERACA) {
        let _ = std::fs::remove_file(dir.join(meno));
    }
}

impl Zber {
    pub fn novy(dir: PathBuf, zdroje: Vec<Box<dyn ZdrojPozadi + Send>>, limit_bajtov: u64) -> Zber {
        Zber {
            dir,
            zoznam: Vec::new(),
            pokusy: Pokusy::default(),
            zdroje: zdroje
                .into_iter()
                .map(|z| {
                    let l = z.limity();
                    (z, Strazca::novy(l))
                })
                .collect(),
            limit_bajtov,
            stat: Statistika::default(),
            nacitany: false,
            posledny_titul: None,
            chyba_zapisu_do: None,
        }
    }

    /// Prvý krok: zoznam a pokusy z disku, siroty (obrázok bez riadku, rozpísaný `.tmp`) preč.
    fn nacitaj(&mut self) {
        if self.nacitany {
            return;
        }
        self.nacitany = true;
        self.zoznam = kp::citaj_zoznam(&self.dir);
        self.pokusy = Pokusy::z_textu(&std::fs::read_to_string(self.dir.join(POKUSY)).unwrap_or_default());
        let mena: HashSet<&str> = self.zoznam.iter().map(|z| z.subor.as_str()).collect();
        for e in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let m = e.file_name().to_string_lossy().into_owned();
            if let Some(z) = m.strip_suffix(".tmp").filter(|z| kp::je_meno_obrazka(z)) {
                let _ = std::fs::remove_file(self.dir.join(format!("{z}.tmp")));
            } else if kp::je_meno_obrazka(&m) && !mena.contains(m.as_str()) {
                zmaz_obrazok(&self.dir, &m);
            }
        }
        // riadky bez súboru (zmazané inde) preč
        let dir = self.dir.clone();
        self.zoznam.retain(|z| dir.join(&z.subor).is_file());
    }

    fn zapis_zoznam(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        zapis_atomicky(&self.dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&self.zoznam).as_bytes())
    }

    fn zapis_pokus(&mut self, den: u32, zdroj: &str, t: &Titul, tmdb: Option<u64>, p: Pokus) {
        let r = Pokusy::riadok(den, zdroj, t, tmdb, p);
        self.pokusy.pridaj_riadok(&r);
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join(POKUSY)) {
            let _ = f.write_all(r.as_bytes()).and_then(|_| f.sync_all());
        }
    }

    pub fn bajtov(&self) -> u64 {
        self.zoznam.iter().map(|z| z.bajtov).sum()
    }

    /// Koľko pozadí titul má (rovnaký TMDB titul alebo rovnaká položka knižnice).
    fn ma(&self, t: &Titul, tmdb: Option<u64>) -> usize {
        self.zoznam
            .iter()
            .filter(|z| {
                (z.druh == t.druh && tmdb == Some(z.tmdb)) || (z.kniznica == t.kniznica && z.id_s3 == t.id_s3)
            })
            .count()
    }

    /// **Upratovanie:** obrázky staršie ako 120 dní (TMDB) a nad limit (najstaršie tituly) preč; zoznam v poradí zberu.
    fn uprac(&mut self, katalog: &[Titul], dnes: u32) {
        let pred = self.zoznam.len();
        let dir = self.dir.clone();
        let mut zmazane_120 = 0;
        self.zoznam.retain(|z| {
            let stary = dnes >= z.den.saturating_add(kp::OBNOVIT_PO_DNOCH);
            if stary {
                zmaz_obrazok(&dir, &z.subor);
                zmazane_120 += 1;
            }
            !stary
        });
        self.stat.zmazane_120 += zmazane_120;
        let poradie = poradie_titulov(katalog);
        let rank = |z: &kp::Zaznam| poradie.get(&(z.druh, z.tmdb)).copied().unwrap_or(usize::MAX);
        self.zoznam.sort_by_key(|z| rank(z));
        let mut bajtov = self.bajtov();
        while bajtov > self.limit_bajtov {
            let Some(z) = self.zoznam.pop() else { break };
            bajtov -= z.bajtov;
            zmaz_obrazok(&dir, &z.subor);
            self.stat.zmazane_miesto += 1;
            if let Some(t) =
                katalog.iter().find(|t| t.druh == z.druh && t.id_s3 == z.id_s3 && t.kniznica == z.kniznica)
            {
                let t = t.clone();
                self.zapis_pokus(dnes, "-", &t, Some(z.tmdb), Pokus::Miesto);
            }
        }
        if self.zoznam.len() != pred {
            let _ = self.zapis_zoznam();
        }
    }

    /// Najhoršie (najstaršie) poradie titulu v priečinku, keď je plný; inak `None`.
    fn najhorsie_pri_plnom(&self, katalog: &[Titul]) -> Option<usize> {
        if self.bajtov() + kp::NAJVIAC_BAJTOV_OBRAZKA as u64 <= self.limit_bajtov {
            return None;
        }
        let poradie = poradie_titulov(katalog);
        Some(
            self.zoznam
                .iter()
                .map(|z| poradie.get(&(z.druh, z.tmdb)).copied().unwrap_or(usize::MAX))
                .max()
                .unwrap_or(0),
        )
    }

    /// Zdroj pre titul: vie ho, má kľúč, nie je v ústupe ani na dennom strope; z nich **najviac voľného limitu dnes**.
    fn zdroj_pre(&self, t: &Titul, teraz: Instant, dnes: u32) -> Option<usize> {
        self.zdroje
            .iter()
            .enumerate()
            .filter_map(|(i, (z, s))| {
                let k = z.kluc()?;
                let volne = z.limity().titulov_za_den.saturating_sub(self.pokusy.dnes(dnes, z.meno()));
                (z.vie(t) && volne > 0 && !s.v_ustupe(teraz, k)).then_some((i, volne))
            })
            .max_by_key(|(_, v)| *v)
            .map(|(i, _)| i)
    }

    /// Najkratšie čakanie zdrojov, ktoré majú kľúč a dnes ešte limit (žiadny zdroj nemôže → `None`).
    fn cakanie_zdrojov(&self, teraz: Instant, dnes: u32) -> Option<Duration> {
        self.zdroje
            .iter()
            .filter_map(|(z, s)| {
                let k = z.kluc()?;
                (z.limity().titulov_za_den > self.pokusy.dnes(dnes, z.meno())).then_some(())?;
                match s.smie(teraz, k) {
                    Smie::Ano => Some(Duration::ZERO),
                    Smie::Cakaj(d) => Some(d),
                    Smie::KlucOdmietnuty => None,
                }
            })
            .min()
    }

    /// **Jeden krok:** najviac jeden titul – prvý v poradí zberu, ktorý pozadie potrebuje a smie sa pýtať.
    pub fn krok(
        &mut self,
        katalog: &[Titul],
        siet: &mut dyn pz::SietPozadi,
        h: &mut dyn Hodiny,
        dnes: u32,
    ) -> Krok {
        self.nacitaj();
        self.uprac(katalog, dnes);
        let teraz = h.teraz();
        if let Some(t) = self.chyba_zapisu_do.filter(|t| *t > teraz) {
            return Krok::Cakaj(t - teraz);
        }
        if let Some(t) = self.posledny_titul.map(|p| p + TITUL_KAZDYCH).filter(|t| *t > teraz) {
            return Krok::Cakaj(t - teraz);
        }
        let Some(cakaj) = self.cakanie_zdrojov(teraz, dnes) else { return Krok::Nic };
        if !cakaj.is_zero() && self.zdroje.iter().all(|(z, s)| z.kluc().is_none_or(|k| s.v_ustupe(teraz, k)))
        {
            return Krok::Cakaj(cakaj);
        }
        let najhorsie = self.najhorsie_pri_plnom(katalog);
        let mut volba = None;
        for (rank, t) in katalog.iter().enumerate() {
            if najhorsie.is_some_and(|n| rank >= n) {
                break;
            }
            let chce = if rank < NAJNOVSICH_S_DVOMI { 2 } else { 1 };
            let tmdb = t.tmdb.or(self.pokusy.tmdb(t));
            let ma = self.ma(t, tmdb);
            // pozadia titulu prídu naraz (najnovším dve) – titul s pozadím sa znova pýta až po ich zmazaní (120 dní)
            if ma > 0 || !self.pokusy.smie(t, dnes) {
                continue;
            }
            if let Some(i) = self.zdroj_pre(t, teraz, dnes) {
                volba = Some((t.clone(), tmdb, chce, i));
                break;
            }
        }
        let Some((t, tmdb, kolko, i)) = volba else { return Krok::Nic };
        self.posledny_titul = Some(teraz);
        let (zdroj, strazca) = &mut self.zdroje[i];
        let kluc = zdroj.kluc().unwrap_or(0);
        let meno = zdroj.meno();
        let mut poziadaj = |adresa: &str, polia: &[(&str, &str)], najviac: usize| {
            if !zdroj_povoleny(meno, adresa) {
                return None;
            }
            loop {
                let teraz = h.teraz();
                match strazca.smie(teraz, kluc) {
                    Smie::Ano => break,
                    Smie::Cakaj(d) if d <= strazca.limity.tempo => h.spi(d),
                    _ => return None,
                }
            }
            let teraz = h.teraz();
            strazca.odoslane(teraz);
            let o = siet.ziadaj(adresa, polia, najviac);
            match &o {
                Ok(o) => strazca.odpoved(h.teraz(), Some(o.stav), o.retry_after.as_deref(), kluc),
                Err(_) => strazca.odpoved(h.teraz(), None, None, kluc),
            }
            o.ok()
        };
        let v = zdroj.ziskaj(&t, tmdb, kolko, &mut poziadaj);
        self.spracuj(&t, meno, v, katalog, dnes, teraz)
    }

    fn spracuj(
        &mut self,
        t: &Titul,
        zdroj: &str,
        v: Vysledok,
        katalog: &[Titul],
        dnes: u32,
        teraz: Instant,
    ) -> Krok {
        match v {
            Vysledok::Obrazky { tmdb, obrazky } => {
                let mut nove = 0;
                for (cesta, data) in obrazky {
                    let Some(subor) = kp::meno_suboru(t.druh, tmdb, &cesta) else { continue };
                    if self.zoznam.iter().any(|z| z.subor == subor) {
                        continue;
                    }
                    if let Err(e) = std::fs::create_dir_all(&self.dir)
                        .and_then(|_| zapis_atomicky(&self.dir.join(&subor), &data))
                    {
                        self.chyba_zapisu_do = Some(teraz + PO_CHYBE_ZAPISU);
                        return Krok::Hotovo(Some(format!(
                            "pozadia šetriča: obrázok sa nezapísal ({:?}) – ďalší pokus o 6 h",
                            e.kind()
                        )));
                    }
                    self.zoznam.push(kp::Zaznam {
                        subor,
                        druh: t.druh,
                        tmdb,
                        id_s3: t.id_s3.clone(),
                        rok: t.rok,
                        nazov: t.nazov.clone(),
                        povodny: t.povodny.clone().unwrap_or_default(),
                        den: dnes,
                        sha256: kp::sha256(&data),
                        cesta,
                        bajtov: data.len() as u64,
                        kniznica: t.kniznica.clone(),
                    });
                    nove += 1;
                }
                self.stat.stiahnute += nove;
                self.zapis_pokus(dnes, zdroj, t, Some(tmdb), Pokus::Ok);
                self.uprac(katalog, dnes);
                let _ = self.zapis_zoznam();
                Krok::Hotovo(None)
            }
            Vysledok::Nenaslo => {
                self.stat.nenaslo += 1;
                self.zapis_pokus(dnes, zdroj, t, None, Pokus::Nenaslo);
                Krok::Hotovo(None)
            }
            Vysledok::BezPozadia { tmdb } => {
                self.stat.bez_pozadia += 1;
                self.zapis_pokus(dnes, zdroj, t, Some(tmdb), Pokus::BezPozadia);
                Krok::Hotovo(None)
            }
            Vysledok::Prerusene { tmdb } => {
                if tmdb.is_some() && t.tmdb.is_none() && self.pokusy.tmdb(t).is_none() {
                    self.zapis_pokus(dnes, zdroj, t, tmdb, Pokus::Hladane);
                }
                Krok::Cakaj(Duration::from_secs(60))
            }
        }
    }

    /// Súhrn do denníka (len čísla a kódy odpovedí) – a vynuluje počty.
    pub fn suhrn(&mut self, dnes: u32) -> String {
        let s = std::mem::take(&mut self.stat);
        let mut t = format!(
            "pozadia šetriča (H484): obrázkov {}, {} MB; za hodinu stiahnuté {}, nenájdené {}, bez pozadia {}, \
             zmazané po 120 dňoch {}, pre limit {}",
            self.zoznam.len(),
            self.bajtov() >> 20,
            s.stiahnute,
            s.nenaslo,
            s.bez_pozadia,
            s.zmazane_120,
            s.zmazane_miesto
        );
        for (z, st) in &mut self.zdroje {
            t += &format!(
                "; {} dnes titulov {}/{}, odpovede {}",
                z.meno(),
                self.pokusy.dnes(dnes, z.meno()),
                z.limity().titulov_za_den,
                st.kody()
            );
        }
        t
    }
}

/// Zdroj smie len na svoje adresy (TMDB – API a obrázky TMDB); **server Kinovne nikdy**.
fn zdroj_povoleny(meno: &str, adresa: &str) -> bool {
    match meno {
        "tmdb" => pz::je_adresa_tmdb(adresa),
        _ => false,
    }
}

/// Poradie titulov katalógu: (druh, TMDB id) → poradie.
fn poradie_titulov(katalog: &[Titul]) -> HashMap<(Druh, u64), usize> {
    let mut m = HashMap::new();
    for (i, t) in katalog.iter().enumerate() {
        if let Some(id) = t.tmdb {
            m.entry((t.druh, id)).or_insert(i);
        }
    }
    m
}

// ------------------------------------------------------------------------------------------------ PC zrkadlo

static POSLEDNY_SUHRN_PC: Mutex<String> = Mutex::new(String::new());

/// **PC (zrkadlo) po synchronizácii:** zmaže obrázky, ktoré server zmazal (nie sú v ZOZNAM.TXT a sú staršie ako
/// hodina) alebo ktoré sú staršie ako 120 dní od stiahnutia z TMDB – **len obrázky tohto priečinka** (výnimka TMDB).
/// Bez ZOZNAM.TXT nič. Vráti riadok do okna (počet a veľkosť, bez mien) – len pri zmene.
pub fn uprac_zrkadlo(koren: &Path, dnes: u32) -> Option<String> {
    let dir = priecinok(koren);
    let t = std::fs::read_to_string(dir.join(kp::ZOZNAM)).ok()?;
    let zoznam = kp::zoznam_z_textu(&t);
    let platne: HashSet<&str> = zoznam
        .iter()
        .filter(|z| dnes < z.den.saturating_add(kp::OBNOVIT_PO_DNOCH))
        .map(|z| z.subor.as_str())
        .collect();
    let mut n = 0u64;
    let mut bajtov = 0u64;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let m = e.file_name().to_string_lossy().into_owned();
        if !kp::je_meno_obrazka(&m) {
            continue;
        }
        let meta = e.metadata().ok();
        if platne.contains(m.as_str()) {
            n += 1;
            bajtov += meta.map_or(0, |x| x.len());
            continue;
        }
        let stary = meta
            .and_then(|x| x.modified().ok())
            .and_then(|c| c.elapsed().ok())
            .is_none_or(|d| d >= SIROTA_PO);
        if stary || zoznam.iter().any(|z| z.subor == m) {
            zmaz_obrazok(&dir, &m);
        }
    }
    let riadok = format!(
        "pozadia šetriča (H484): v priečinku {}\\ {n} obrázkov, {} MB",
        kp::PRIECINOK_ZBERACA,
        bajtov >> 20
    );
    let mut g = POSLEDNY_SUHRN_PC.lock().unwrap_or_else(|e| e.into_inner());
    (*g != riadok).then(|| {
        *g = riadok.clone();
        riadok
    })
}

/// **PC po synchronizácii** ([`uprac_zrkadlo`] s dnešným dňom) – riadok do denníka len pri zmene.
pub fn po_synchronizacii(koren: &Path, hlas: &dyn Fn(&str)) {
    if let Some(r) = uprac_zrkadlo(koren, sklenik_korene::krajiny::dnes()) {
        hlas(&r);
    }
}

// ------------------------------------------------------------------------------------------------ vlákno

/// **Vlákno zberu (len server zberača):** pokoj, chlad, rozvrh; potom kroky [`Zber::krok`]. Do denníka len čísla.
pub fn spusti(
    koren: PathBuf,
    sledovanie: Option<PathBuf>,
    hlas: Arc<dyn Fn(&str) + Send + Sync>,
    brana: Arc<dyn Fn() -> crate::setrice::Brana + Send + Sync>,
) {
    let _ = std::thread::Builder::new().name("pozadia-tmdb".into()).spawn(move || {
        let ua = crate::krajiny::user_agent();
        let tmdb = pz::Tmdb { kluc: None, ua: ua.clone() };
        let mut zber = Zber::novy(priecinok(&koren), vec![Box::new(tmdb)], LIMIT_GB << 30);
        let mut siet = pz::Https::default();
        let mut tituly: Vec<Titul> = Vec::new();
        let mut katalog_od: Option<Instant> = None;
        let mut suhrn_od = Instant::now();
        let mut stav = String::new();
        // stav čakania do denníka len pri zmene
        let ohlas = |stav: &mut String, t: String| {
            if *stav != t {
                hlas(&t);
                *stav = t;
            }
        };
        hlas("pozadia šetriča (H484): server zbiera pozadia z TMDB do _setric-pozadia\\ (najnovšie tituly najprv)");
        loop {
            let pokoj = crate::krajiny::do_pokoja();
            if !pokoj.is_zero() {
                std::thread::sleep(pokoj.max(Duration::from_secs(5)));
                continue;
            }
            if crate::krajiny::teplota().is_some_and(|t| t >= crate::krajiny::TEPLO_MC) {
                ohlas(&mut stav, "pozadia šetriča: čaká – procesor servera je teplý".into());
                std::thread::sleep(Duration::from_secs(60));
                continue;
            }
            let br = brana();
            if let Err(d) = crate::rozvrh::ROZVRH.rozvrh(&koren, true).smie_teraz(br.minuta_dna, br.prednost, &br.okna_merani) {
                ohlas(&mut stav, format!("pozadia šetriča: čaká – {d} (rozvrh H335)"));
                std::thread::sleep(Duration::from_secs(120));
                continue;
            }
            // kľúč a limit z nastavenia (PC → server) alebo z poľa Kľúč TMDB okna – nikdy do denníka
            let (kluc, gb) = crate::krajiny::pre_pozadia(sledovanie.as_deref());
            zber.limit_bajtov = gb.unwrap_or(LIMIT_GB) << 30;
            zber.zdroje[0].0 = Box::new(pz::Tmdb { kluc: kluc.and_then(|k| pz::KlucTmdb::z_textu(k.odhal())), ua: ua.clone() });
            if katalog_od.is_none_or(|t| t.elapsed() >= Duration::from_secs(3600)) {
                tituly = katalog(&koren);
                katalog_od = Some(Instant::now());
            }
            let dnes = sklenik_korene::krajiny::dnes();
            let krok = zber.krok(&tituly, &mut siet, &mut Skutocne, dnes);
            if suhrn_od.elapsed() >= SUHRN_KAZDYCH {
                suhrn_od = Instant::now();
                hlas(&zber.suhrn(dnes));
            }
            match krok {
                Krok::Nic => {
                    let bez_kluca = zber.zdroje.iter().all(|(z, _)| z.kluc().is_none());
                    let t = if bez_kluca {
                        "pozadia šetriča: bez kľúča TMDB (pole Kľúč TMDB v okne zberača) – nič sa nesťahuje".into()
                    } else {
                        format!("pozadia šetriča: nič na práci (titulov v knižniciach {})", tituly.len())
                    };
                    ohlas(&mut stav, t);
                    std::thread::sleep(Duration::from_secs(600));
                }
                Krok::Cakaj(d) => std::thread::sleep(d.clamp(Duration::from_secs(1), Duration::from_secs(3600))),
                Krok::Hotovo(r) => {
                    stav.clear();
                    if let Some(r) = r {
                        hlas(&r);
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::pozadia_zdroje::{KlucTmdb, OdpovedSiete, SietPozadi, Tmdb};
    use std::collections::VecDeque;

    const KLUC_V3: &str = "0123456789abcdef0123456789abcdef";
    const K1: &str = "0123456789abcdef";
    const K2: &str = "fedcba9876543210";

    fn docasny(meno: &str) -> PathBuf {
        let tmp = if cfg!(target_family = "wasm") { PathBuf::from(".") } else { std::env::temp_dir() };
        let d = tmp.join(format!("h484-zberac-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Uložená knižnica v tvare súboru zberača (H460): `OKS1`, hlavička knižnice, riadok JSON (vymyslené tituly).
    /// Položka vymyslenej knižnice: id, druh servera, názov, rok, TMDB.
    type PolozkaKniznice<'a> = (&'a str, &'a str, &'a str, Option<u32>, Option<u64>);

    fn kniznica(polozky: &[PolozkaKniznice<'_>]) -> Vec<u8> {
        let items: Vec<String> = polozky
            .iter()
            .map(|(id, druh, nazov, rok, tmdb)| {
                let mut o = format!(r#""{id}":{{"id":"{id}","kind":"{druh}","title":"{nazov}""#);
                if let Some(r) = rok {
                    o += &format!(r#","year":{r}"#);
                }
                if let Some(t) = tmdb {
                    o += &format!(r#","tmdb_id":{t}"#);
                }
                o + "}"
            })
            .collect();
        let ids: Vec<String> = polozky.iter().map(|p| format!("\"{}\"", p.0)).collect();
        let json = format!(
            r##"{{"orchidea":"s3-kniznica-1","kluc":"#kniznica-titulov","next_cursor":null,"cas":1,"items":{{{}}},"blocks":[{{"id":"kniznica","type":"row","item_ids":[{}]}}]}}"##,
            items.join(","),
            ids.join(",")
        );
        let obsah = format!("s3-kniznica-titulov-1\tserver=\tcela=1\tnovinky=1\n{json}\n");
        sklenik_korene::kniznica_s3::subor_do_bajtov(5, obsah.as_bytes())
    }

    fn titul(id: &str, rok: u32, tmdb: Option<u64>, poradie: usize) -> Titul {
        Titul {
            kniznica: K1.into(),
            id_s3: id.into(),
            druh: Druh::Film,
            nazov: format!("Vymyslený {id}"),
            povodny: None,
            rok: Some(rok),
            tmdb,
            imdb: None,
            poradie,
        }
    }

    /// **H484 – katalóg a poradie:** tituly z uložených knižníc (bez siete), TMDB id z označení (sporné nie),
    /// najnovšie najprv (rok, potom poradie pridania), bez roka na koniec, rovnaký titul z dvoch knižníc raz.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_katalog_najnovsie_najprv() {
        let koren = docasny("katalog");
        let d = koren.join(sklenik_korene::kniznica_s3::PRIECINOK);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join(format!("{K1}.txt")),
            kniznica(&[
                ("a", "movie", "Vymyslený A", Some(2019), None),
                ("b", "series", "Vymyslený B", Some(2024), None),
                ("c", "movie", "Vymyslený C", None, None),
                ("d", "movie", "Vymyslený D", Some(2024), Some(77)),
                ("e", "episode", "Diel", Some(2025), None),
            ]),
        )
        .unwrap();
        std::fs::write(
            d.join(format!("{K2}.txt")),
            kniznica(&[("x", "movie", "Vymyslený D", Some(2024), Some(77))]),
        )
        .unwrap();
        std::fs::write(d.join("zly-kluc.txt"), b"x").unwrap();
        let o = koren.join(sklenik_korene::krajiny::PRIECINOK);
        std::fs::create_dir_all(&o).unwrap();
        std::fs::write(
            o.join(sklenik_korene::oznacenia_s3::SUBOR),
            "1111111111111111|b|serial|55|-|2026-12-01\r\n\
             1111111111111111|a|film|10|-|2026-12-01\r\n2222222222222222|a|film|11|-|2026-12-01\r\n",
        )
        .unwrap();
        let k = katalog(&koren);
        let p: Vec<(&str, Option<u64>)> = k.iter().map(|t| (t.id_s3.as_str(), t.tmdb)).collect();
        // 2024: x (TMDB 77, v svojej knižnici naposledy pridaný) a b; d je ten istý titul ako x – raz;
        // a (2019 – sporné TMDB id → bez), c (bez roka) na koniec; diel seriálu nie
        assert_eq!(p, [("x", Some(77)), ("b", Some(55)), ("a", None), ("c", None)]);
        assert_eq!((k[0].kniznica.as_str(), k[1].druh), (K2, Druh::Serial));
        assert!(!format!("{k:?}").contains("Vymyslený"), "Debug bez názvov");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// Zaznamenaná žiadosť: čas, adresa, polia hlavičky.
    type Ziadost = (Instant, String, Vec<(String, String)>);

    /// Falošná sieť: odpovede podľa začiatku adresy, záznam (čas, adresa, polia).
    struct Siet {
        odpovede: Vec<(String, VecDeque<OdpovedSiete>)>,
        ziadosti: Vec<Ziadost>,
        hodiny: std::rc::Rc<std::cell::Cell<Instant>>,
    }

    impl SietPozadi for Siet {
        fn ziadaj(&mut self, a: &str, polia: &[(&str, &str)], _: usize) -> Result<OdpovedSiete, String> {
            self.ziadosti.push((
                self.hodiny.get(),
                a.to_string(),
                polia.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ));
            for (z, q) in &mut self.odpovede {
                if a.starts_with(z.as_str()) {
                    return q.pop_front().ok_or_else(|| "spojenie (ConnectionRefused)".to_string());
                }
            }
            Ok(OdpovedSiete { stav: 404, retry_after: None, telo: vec![] })
        }
    }

    struct Hod(std::rc::Rc<std::cell::Cell<Instant>>);
    impl Hodiny for Hod {
        fn teraz(&mut self) -> Instant {
            self.0.get()
        }
        fn spi(&mut self, d: Duration) {
            self.0.set(self.0.get() + d);
        }
    }

    fn ok(telo: &str) -> OdpovedSiete {
        OdpovedSiete { stav: 200, retry_after: None, telo: telo.as_bytes().to_vec() }
    }
    fn jpeg(n: usize) -> OdpovedSiete {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0];
        v.resize(n, 7);
        OdpovedSiete { stav: 200, retry_after: None, telo: v }
    }
    fn stav(s: u16, ra: Option<&str>) -> OdpovedSiete {
        OdpovedSiete { stav: s, retry_after: ra.map(str::to_string), telo: vec![] }
    }
    fn obrazky(cesty: &[&str]) -> String {
        let b: Vec<String> = cesty
            .iter()
            .map(|c| {
                format!(
                    r#"{{"file_path":"{c}","width":1920,"height":1080,"vote_average":5,"iso_639_1":null}}"#
                )
            })
            .collect();
        format!(r#"{{"backdrops":[{}]}}"#, b.join(","))
    }

    fn zber(dir: &Path, limit: u64) -> Zber {
        let t = Tmdb { kluc: KlucTmdb::z_textu(KLUC_V3), ua: "ORCHIDEA-zberac/skuska".into() };
        Zber::novy(dir.join(kp::PRIECINOK_ZBERACA), vec![Box::new(t)], limit)
    }

    fn siet(hodiny: &std::rc::Rc<std::cell::Cell<Instant>>, odp: Vec<(String, Vec<OdpovedSiete>)>) -> Siet {
        Siet {
            odpovede: odp.into_iter().map(|(a, v)| (a, v.into())).collect(),
            ziadosti: Vec::new(),
            hodiny: hodiny.clone(),
        }
    }

    /// Kroky, kým nie je nič na práci (čakanie = posun falošných hodín).
    fn dobehni(z: &mut Zber, k: &[Titul], s: &mut Siet, h: &mut Hod, dnes: u32) -> usize {
        let mut n = 0;
        for _ in 0..200 {
            match z.krok(k, s, h, dnes) {
                Krok::Nic => break,
                Krok::Cakaj(d) => h.spi(d),
                Krok::Hotovo(_) => n += 1,
            }
        }
        n
    }

    /// **H484 – zber:** najnovší titul prvý, hľadanie bez TMDB id, 1 požiadavka TMDB najviac za 4 s, len adresy
    /// TMDB (Kinovňa nikdy), kľúč v3 len v adrese API (obrázky bez neho), User-Agent ORCHIDEA; ZOZNAM.TXT s názvami
    /// a SHA-256, POKUSY.TXT bez názvov a kľúča; titul sa do 30 dní nepýta znova (ani „nenašlo sa“), potom áno;
    /// po 120 dňoch obrázok preč; súhrn do denníka len čísla.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_zber_poradie_tempo_30_a_120_dni() {
        let koren = docasny("zber");
        let hod = std::rc::Rc::new(std::cell::Cell::new(Instant::now()));
        let mut h = Hod(hod.clone());
        let k = vec![
            titul("novy", 2025, Some(500), 0),
            titul("hladany", 2023, None, 1),
            titul("nenajdeny", 2001, None, 2),
        ];
        let mut s = siet(
            &hod,
            vec![
                (format!("{}movie/500/images", pz::API_TMDB), vec![ok(&obrazky(&["/n1.jpg", "/n2.jpg"]))]),
                (
                    format!("{}search/movie?query=Vymyslen%C3%BD%20hladany", pz::API_TMDB),
                    vec![ok(
                        r#"{"results":[{"id":600,"title":"Vymyslený hladany","release_date":"2023-02-02"}]}"#,
                    )],
                ),
                (format!("{}movie/600/images", pz::API_TMDB), vec![ok(&obrazky(&["/h1.jpg"]))]),
                (
                    format!("{}search/movie", pz::API_TMDB),
                    vec![ok(r#"{"results":[]}"#), ok(r#"{"results":[]}"#)],
                ),
                (pz::OBRAZKY_TMDB.to_string(), vec![jpeg(5000), jpeg(6000), jpeg(7000)]),
            ],
        );
        let mut z = zber(&koren, 10 << 30);
        let dnes = 20_500;
        assert_eq!(dobehni(&mut z, &k, &mut s, &mut h, dnes), 3);
        let adresy: Vec<&str> = s.ziadosti.iter().map(|x| x.1.as_str()).collect();
        assert!(adresy[0].contains("movie/500/images"), "najnovší titul prvý: {adresy:?}");
        assert!(adresy.iter().all(|a| pz::je_adresa_tmdb(a)), "len TMDB – Kinovňa nikdy");
        for w in s.ziadosti.windows(2) {
            assert!(w[1].0 - w[0].0 >= Duration::from_secs(4), "1 požiadavka za 4 s");
        }
        for (_, a, polia) in &s.ziadosti {
            assert_eq!(a.contains(KLUC_V3), a.starts_with(pz::API_TMDB), "kľúč v3 len v adrese API");
            assert!(polia.iter().any(|(k, v)| k == "User-Agent" && v.starts_with("ORCHIDEA")));
        }
        let dir = priecinok(&koren);
        let zoz = kp::citaj_zoznam(&dir);
        // najnovší titul (prvých 200) dve pozadia, hľadaný jedno; nenájdený nič
        assert_eq!(
            zoz.iter().map(|z| z.subor.as_str()).collect::<Vec<_>>(),
            ["tmdb-f-500-n1.jpg", "tmdb-f-500-n2.jpg", "tmdb-f-600-h1.jpg"]
        );
        assert_eq!(zoz[2].nazov, "Vymyslený hladany");
        assert_eq!(zoz[0].sha256, kp::sha256(&std::fs::read(dir.join(&zoz[0].subor)).unwrap()));
        let pokusy = std::fs::read_to_string(dir.join(POKUSY)).unwrap();
        assert!(!pokusy.contains("Vymyslený") && !pokusy.contains(KLUC_V3), "{pokusy}");
        assert!(pokusy.contains("|nenajdeny|-|nenaslo"));
        let zoznam_text = std::fs::read_to_string(dir.join(kp::ZOZNAM)).unwrap();
        assert!(!zoznam_text.contains(KLUC_V3));
        let r = z.suhrn(dnes);
        assert!(
            r.contains("obrázkov 3") && r.contains("tmdb dnes titulov 3/800") && r.contains("200×"),
            "{r}"
        );
        assert!(!r.contains("Vymyslený") && !r.contains("novy"), "súhrn bez mien: {r}");
        // nový beh (reštart) – nič znova do 30 dní
        let n = s.ziadosti.len();
        let mut z = zber(&koren, 10 << 30);
        assert_eq!(dobehni(&mut z, &k, &mut s, &mut h, dnes + 29), 0);
        assert_eq!(s.ziadosti.len(), n, "do 30 dní žiadna požiadavka");
        // po 30 dňoch sa „nenašlo sa“ skúsi znova (jedno hľadanie), hotové tituly nie
        assert_eq!(dobehni(&mut z, &k, &mut s, &mut h, dnes + 30), 1);
        assert_eq!(s.ziadosti.len(), n + 1);
        assert!(s.ziadosti[n].1.contains("search/movie?query=Vymyslen%C3%BD%20nenajdeny"));
        // po 120 dňoch obrázky preč (podmienky TMDB) – POKUSY ostávajú
        let mut z = zber(&koren, 10 << 30);
        assert_eq!(z.krok(&[], &mut s, &mut h, dnes + 120), Krok::Nic);
        assert!(kp::citaj_zoznam(&dir).is_empty());
        assert!(!dir.join("tmdb-f-500-n1.jpg").exists() && dir.join(POKUSY).exists());
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H484 – šetrnosť:** 429 → titul sa nezapamätá a zber čaká (Retry-After); 401 → nič, kým sa kľúč nezmení;
    /// denný strop 800 titulov; zdroj bez kľúča nič.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_zber_429_401_a_denny_strop() {
        let koren = docasny("limity");
        let hod = std::rc::Rc::new(std::cell::Cell::new(Instant::now()));
        let mut h = Hod(hod.clone());
        let k = vec![titul("a", 2025, Some(1), 0)];
        let mut s = siet(
            &hod,
            vec![(format!("{}movie/1/images", pz::API_TMDB), vec![stav(429, Some("120")), stav(401, None)])],
        );
        let mut z = zber(&koren, 10 << 30);
        assert_eq!(z.krok(&k, &mut s, &mut h, 100), Krok::Cakaj(Duration::from_secs(60)));
        assert!(!priecinok(&koren).join(POKUSY).exists(), "429 – titul sa nezapamätá");
        h.spi(Duration::from_secs(60));
        assert!(
            matches!(z.krok(&k, &mut s, &mut h, 100), Krok::Cakaj(d) if d == Duration::from_secs(60)),
            "Retry-After"
        );
        assert_eq!(s.ziadosti.len(), 1);
        h.spi(Duration::from_secs(61));
        z.krok(&k, &mut s, &mut h, 100);
        assert_eq!(s.ziadosti.len(), 2);
        h.spi(Duration::from_secs(3600));
        assert_eq!(z.krok(&k, &mut s, &mut h, 100), Krok::Nic, "401 – kľúč odmietnutý");
        assert_eq!(s.ziadosti.len(), 2);
        // iný kľúč smie znova
        z.zdroje[0].0 =
            Box::new(Tmdb { kluc: KlucTmdb::z_textu("abcdefabcdefabcdefabcdefabcdef12"), ua: "x".into() });
        let mut s = siet(&hod, vec![]);
        z.krok(&k, &mut s, &mut h, 100);
        assert_eq!(s.ziadosti.len(), 1);
        // bez kľúča nič
        z.zdroje[0].0 = Box::new(Tmdb { kluc: None, ua: "x".into() });
        h.spi(Duration::from_secs(60));
        assert_eq!(z.krok(&k, &mut s, &mut h, 100), Krok::Nic);
        // denný strop: 800 titulov dnes → nič
        let dir = priecinok(&koren);
        let mut t = String::new();
        for i in 0..800 {
            t += &format!("{}|tmdb|film|x{i}|-|nenaslo\r\n", sklenik_korene::krajiny::datum(200));
        }
        std::fs::write(dir.join(POKUSY), t).unwrap();
        let mut z = zber(&koren, 10 << 30);
        let mut s = siet(&hod, vec![]);
        assert_eq!(z.krok(&[titul("b", 2025, Some(2), 0)], &mut s, &mut h, 200), Krok::Nic);
        assert!(s.ziadosti.is_empty(), "denný strop 800");
        let mut z = zber(&koren, 10 << 30);
        h.spi(Duration::from_secs(60));
        z.krok(&[titul("b", 2025, Some(2), 0)], &mut s, &mut h, 201);
        assert_eq!(s.ziadosti.len(), 1, "nový deň");
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H484 – limit veľkosti:** pri plnom priečinku idú preč obrázky **najstarších titulov** (nie najstarších
    /// stiahnutí) a starší titul sa vôbec nesťahuje (žiadne sťahovanie dookola).
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_limit_velkosti_najstarsie_tituly_prec() {
        let koren = docasny("limit");
        let hod = std::rc::Rc::new(std::cell::Cell::new(Instant::now()));
        let mut h = Hod(hod.clone());
        // poradie: t0 najnovší … t3 najstarší; všetko mimo prvých 200 netreba – jedno pozadie stačí
        let k: Vec<Titul> =
            (0..4).map(|i| titul(&format!("t{i}"), 2020 - i as u32, Some(10 + i as u64), i)).collect();
        let velky = kp::NAJVIAC_BAJTOV_OBRAZKA;
        let mut odp = Vec::new();
        for i in 0..4 {
            odp.push((
                format!("{}movie/{}/images", pz::API_TMDB, 10 + i),
                vec![ok(&obrazky(&[&format!("/p{i}.jpg")]))],
            ));
        }
        odp.push((pz::OBRAZKY_TMDB.into(), (0..4).map(|_| jpeg(velky)).collect()));
        let mut s = siet(&hod, odp);
        // limit na 2 veľké obrázky; najprv sa stiahnu najstaršie dva (t2, t3 – katalóg mal len ich)
        let mut z = zber(&koren, 2 * velky as u64 + velky as u64 / 2);
        assert_eq!(dobehni(&mut z, &k[2..], &mut s, &mut h, 50), 2);
        // pribudnú novšie tituly: stiahnu sa a vytlačia najstaršie
        let n = dobehni(&mut z, &k, &mut s, &mut h, 51);
        assert_eq!(n, 2);
        let mena: Vec<String> = kp::citaj_zoznam(&priecinok(&koren)).into_iter().map(|z| z.subor).collect();
        assert_eq!(mena, ["tmdb-f-10-p0.jpg", "tmdb-f-11-p1.jpg"], "najnovšie tituly ostali");
        assert!(z.stat.zmazane_miesto >= 2);
        // ďalšie kolo: staršie tituly sa nesťahujú (priečinok je plný novšími)
        let pred = s.ziadosti.len();
        assert_eq!(dobehni(&mut z, &k, &mut s, &mut h, 52), 0);
        assert_eq!(s.ziadosti.len(), pred);
        let _ = std::fs::remove_dir_all(&koren);
    }

    /// **H484 – PC zrkadlo:** zmaže len obrázky, ktoré nie sú v ZOZNAM.TXT (staršie ako hodina) alebo sú staršie ako
    /// 120 dní; iné súbory nikdy; bez ZOZNAM.TXT nič; riadok do okna len pri zmene, bez mien. Synchronizácia:
    /// ZOZNAM.TXT je prepisovaný, priečinok ide len zo servera.
    #[cfg_attr(target_family = "wasm", ignore = "dočasný priečinok")]
    #[test]
    fn h484_pc_zrkadlo_a_synchronizacia() {
        let koren = docasny("pc");
        let dir = priecinok(&koren);
        std::fs::create_dir_all(&dir).unwrap();
        let stary = std::time::SystemTime::now() - Duration::from_secs(7200);
        let zapis = |m: &str, star: bool| {
            let f = std::fs::File::create(dir.join(m)).unwrap();
            std::io::Write::write_all(&mut &f, &[0xFF, 0xD8, 0xFF, 1]).unwrap();
            if star {
                f.set_modified(stary).unwrap();
            }
        };
        zapis("tmdb-f-1-a.jpg", true);
        zapis("tmdb-f-2-b.jpg", true);
        zapis("tmdb-f-3-c.jpg", false);
        zapis("POKUSY.TXT", true);
        zapis("ine.jpg", true);
        assert_eq!(uprac_zrkadlo(&koren, 1000), None, "bez ZOZNAM.TXT nič");
        assert!(dir.join("tmdb-f-2-b.jpg").exists());
        let z = |m: &str, tmdb: u64, cesta: &str, den: u32| kp::Zaznam {
            subor: m.into(),
            druh: Druh::Film,
            tmdb,
            id_s3: "x".into(),
            rok: None,
            nazov: "Vymyslený".into(),
            povodny: String::new(),
            den,
            sha256: "0".repeat(64),
            cesta: cesta.into(),
            bajtov: 4,
            kniznica: K1.into(),
        };
        std::fs::write(dir.join(kp::ZOZNAM), kp::zoznam_do_textu(&[z("tmdb-f-1-a.jpg", 1, "/a.jpg", 990)]))
            .unwrap();
        let r = uprac_zrkadlo(&koren, 1000).unwrap();
        assert!(r.contains("1 obrázkov") && !r.contains("Vymyslený"), "{r}");
        assert!(dir.join("tmdb-f-1-a.jpg").exists());
        assert!(!dir.join("tmdb-f-2-b.jpg").exists(), "server ho zmazal");
        assert!(dir.join("tmdb-f-3-c.jpg").exists(), "nový obrázok – zoznam možno ešte nedošiel");
        assert!(dir.join("POKUSY.TXT").exists() && dir.join("ine.jpg").exists(), "iné súbory nikdy");
        assert_eq!(uprac_zrkadlo(&koren, 1000), None, "bez zmeny bez riadku");
        assert!(uprac_zrkadlo(&koren, 990 + 120).is_some());
        assert!(!dir.join("tmdb-f-1-a.jpg").exists(), "120 dní aj na PC");
        use crate::synchronizacia as sy;
        assert!(
            sy::prepisovany("_setric-pozadia/ZOZNAM.TXT")
                && !sy::prepisovany("_setric-pozadia/tmdb-f-1-a.jpg")
        );
        assert!(
            sy::len_zo_servera("_setric-pozadia/tmdb-f-1-a.jpg") && !sy::len_zo_servera("_setrice/x/y.jpg")
        );
        assert!(
            sy::vynechat("_setric-pozadia/tmdb-f-1-a.jpg.tmp") && !sy::vynechat("_setric-pozadia/POKUSY.TXT")
        );
        let _ = std::fs::remove_dir_all(&koren);
    }
}
