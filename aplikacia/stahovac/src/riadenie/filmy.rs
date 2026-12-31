//! **Filmy a seriály z IPTV pre nové rozhranie**: kategórie, zoznam po stranách s hľadaním a radením, plagáty, detail,
//! označenia a Na stiahnutie. Tvar odpovedí je v `pc/rozhranie/src/program/most.ts`.
//!
//! - Zoznamy a detaily berie [`crate::pracovnik`] (pamäť na disku 12 h). Príkaz na server nikdy nečaká: vráti
//!   `nacitava` a po načítaní príde udalosť. Po chybe sa server znova pýta, až keď príkaz nesie `znova`.
//! - Zo servera stačí jeden zoznam všetkých titulov; kategórie, počty, hľadanie aj radenie sú už z pamäte. Zoznam
//!   jednej kategórie sa pýta, len keď služba celý zoznam nedá.
//! - Kľúče: `f<id>` film, `s<id>` seriál, `d<seriál>.<diel>` diel, `r<seriál>.<číslo>` séria. Adresa ani účet sa
//!   nikdy nevracajú.

use super::Riadenie;
use super::most::{adresa_obrazka, obj, slovo_kinovny, volitelny};
use super::udaje;
use crate::katalog::{Diely, Film};
use crate::kinovna::Hladac;
use crate::pracovnik::{DetailTitulu, KlucObrazka, Poziadavka, TitulVod, ZiadostObrazka, subor_obrazka};
use crate::rozhranie::text_chyby;
use crate::tituly::Oznacenie;
use lyra_iptv::{Chyba, DielXtream, FilmXtream, bez_diakritiky};
use lyra_stiahnutie::kniznica::{bez_znaciek_poskytovatela, nazov_a_rok};
use orchidea_media::json::Json;
use orchidea_tv::iptv::{AkciaStahovania, DruhVod};
use orchidea_tvprogram::stav_titulov::StavVPrograme;
use orchidea_tvprogram::{Druh, Relacia};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Najviac položiek v jednej odpovedi.
const NAJVIAC_NARAZ: usize = 60;
/// Koľko otvorených detailov sa pamätá.
const NAJVIAC_DETAILOV: usize = 30;

type Vysledok = Result<Json, String>;

#[derive(Debug)]
enum Stav<T> {
    Zadane,
    Hotove(T),
    Chyba(String),
}

/// Zoznam zo služby v jej poradí a počty titulov v kategóriách.
#[derive(Debug)]
struct Zoznam {
    ids: Vec<u64>,
    pocty: HashMap<String, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moje {
    Oblubene,
    Chcem,
    Rozpozerane,
    /// od naposledy pozeraného
    Historia,
}

/// Čo si človek v zozname vybral.
#[derive(Debug, PartialEq, Eq)]
struct Vyber {
    druh: DruhVod,
    kategoria: Option<String>,
    moje: Option<Moje>,
    hladat: String,
    radenie: String,
}

#[derive(Debug, Default)]
pub(super) struct Filmy {
    /// zoznam všetkých titulov (`None`) alebo jednej kategórie
    zoznamy: BTreeMap<(DruhVod, Option<String>), Stav<Zoznam>>,
    detaily: BTreeMap<(DruhVod, u64), Stav<DetailTitulu>>,
    poradie_detailov: Vec<(DruhVod, u64)>,
    /// zoradený a vyhľadaný zoznam; ďalšie strany z neho len berú
    vyber: Option<(Vyber, Vec<u64>)>,
    /// tituly označené „chcem vidieť“ a rozpozerané; platia pre jedno spojenie stavov
    chcem: BTreeMap<DruhVod, (u64, Vec<u64>)>,
    rozpozerane: BTreeMap<DruhVod, (u64, Vec<u64>)>,
    /// obrázok na pozadí otvoreného detailu, ktorý ešte nie je na disku
    pozadie: Option<ZiadostObrazka>,
    chyba_kategorii: Option<String>,
}

impl Filmy {
    pub fn caka_zoznam(&self, druh: DruhVod, kategoria: &Option<String>) -> bool {
        matches!(self.zoznamy.get(&(druh, kategoria.clone())), Some(Stav::Zadane))
    }

    pub fn zoznam_prisiel(
        &mut self,
        druh: DruhVod,
        kategoria: Option<String>,
        r: Result<Vec<TitulVod>, Chyba>,
    ) {
        let s = r.map(|v| {
            let mut pocty = HashMap::new();
            for k in v.iter().flat_map(TitulVod::kategorie) {
                *pocty.entry(k.clone()).or_default() += 1;
            }
            Zoznam { ids: v.iter().map(TitulVod::id).collect(), pocty }
        });
        let s = s.map_or_else(|e| Stav::Chyba(text_chyby(&e)), Stav::Hotove);
        self.zoznamy.insert((druh, kategoria), s);
        self.vyber = None;
        self.chcem.remove(&druh);
        self.rozpozerane.remove(&druh);
    }

    pub fn caka_detail(&self, druh: DruhVod, id: u64) -> bool {
        matches!(self.detaily.get(&(druh, id)), Some(Stav::Zadane))
    }

    pub fn detail_prisiel(&mut self, druh: DruhVod, id: u64, r: Result<DetailTitulu, Chyba>) {
        let s = r.map_or_else(|e| Stav::Chyba(text_chyby(&e)), Stav::Hotove);
        self.detaily.insert((druh, id), s);
        self.poradie_detailov.retain(|x| *x != (druh, id));
        self.poradie_detailov.push((druh, id));
        if self.poradie_detailov.len() > NAJVIAC_DETAILOV {
            let najstarsi = self.poradie_detailov.remove(0);
            self.detaily.remove(&najstarsi);
        }
    }

    pub fn kategorie_neprisli(&mut self, chyba: String) {
        self.chyba_kategorii = Some(chyba);
    }

    /// Kategórie sa nepodarilo načítať; filmy a seriály však účet mať môže.
    pub fn chyba(&self) -> bool {
        self.chyba_kategorii.is_some()
    }

    fn detail(&self, druh: DruhVod, id: u64) -> Option<&DetailTitulu> {
        match self.detaily.get(&(druh, id)) {
            Some(Stav::Hotove(d)) => Some(d),
            _ => None,
        }
    }

    fn hotovy(&self, druh: DruhVod, kategoria: Option<&str>) -> Option<&Zoznam> {
        match self.zoznamy.get(&(druh, kategoria.map(String::from))) {
            Some(Stav::Hotove(z)) => Some(z),
            _ => None,
        }
    }
}

/// Stav sťahovaní pre jednu odpoveď.
struct Prace {
    front: HashSet<String>,
    ulohy: HashMap<String, (String, Option<f32>)>,
}

impl Prace {
    fn pridaj(&self, v: &mut Vec<(&str, Json)>, kluc: &str) {
        let uloha = self.ulohy.get(kluc);
        let (stav, uloha) = if self.front.contains(kluc) {
            ("front", None)
        } else {
            (if uloha.is_some() { "uloha" } else { "nic" }, uloha)
        };
        v.push(("stav", stav.into()));
        v.push(("popis", volitelny(uloha.map(|u| u.0.as_str()))));
        v.push(("podiel", desatinne(uloha.and_then(|u| u.1).map(f64::from))));
    }
}

/// Čo príkaz označuje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kluc {
    Titul(DruhVod, u64),
    Diel(u64, String),
    Seria(u64, u32),
}

impl Kluc {
    pub(super) fn citaj(t: &str) -> Option<Kluc> {
        let (druh, zvysok) = t.split_at_checked(1)?;
        let dvojica = || zvysok.split_once('.').and_then(|(s, d)| Some((s.parse().ok()?, d)));
        match druh {
            "f" => Some(Kluc::Titul(DruhVod::Filmy, zvysok.parse().ok()?)),
            "s" => Some(Kluc::Titul(DruhVod::Serialy, zvysok.parse().ok()?)),
            "d" => dvojica().map(|(s, d)| Kluc::Diel(s, d.into())),
            "r" => dvojica().and_then(|(s, r)| Some(Kluc::Seria(s, r.parse().ok()?))),
            _ => None,
        }
    }
}

fn kluc_titulu(druh: DruhVod, id: u64) -> String {
    format!("{}{id}", if druh == DruhVod::Filmy { 'f' } else { 's' })
}

/// Názov bez značiek poskytovateľa a rok, ktorý môže byť aj na konci názvu.
pub(super) fn nazov_titulu(meno: &str, rok: Option<u32>) -> (String, Option<u32>) {
    let (nazov, z_mena) = nazov_a_rok(&bez_znaciek_poskytovatela(meno));
    (nazov, rok.or(z_mena))
}

pub(super) fn plan_titulu(druh: DruhVod, id: u64) -> String {
    match druh {
        DruhVod::Filmy => format!("vod:film:{id}"),
        // celý seriál sa nesťahuje jednou úlohou
        DruhVod::Serialy => String::new(),
    }
}

/// Mená oddelené čiarkou.
fn mena(t: Option<&str>) -> Json {
    let v = t.unwrap_or_default().split(',').map(str::trim).filter(|m| !m.is_empty());
    Json::Pole(v.map(Json::from).collect())
}

/// TMDB má každý obrázok vo viacerých veľkostiach; stačí tá, ktorá sa zmestí na obrazovku.
pub(super) fn primerany_obrazok(adresa: &str, velkost: &str) -> String {
    const TMDB: &str = "image.tmdb.org/t/p/";
    let Some((zaciatok, zvysok)) = adresa.split_once(TMDB) else { return adresa.into() };
    match zvysok.split_once('/') {
        Some((_, subor)) if !subor.is_empty() => format!("{zaciatok}{TMDB}{velkost}/{subor}"),
        _ => adresa.into(),
    }
}

fn hodnotenie(t: &TitulVod) -> Option<f64> {
    let h = match t {
        TitulVod::Film(f) => f.hodnotenie,
        TitulVod::Serial(s) => s.hodnotenie,
    };
    h.filter(|h| *h > 0.0 && *h <= 10.0)
}

fn pridane(t: &TitulVod) -> Option<i64> {
    match t {
        TitulVod::Film(f) => f.pridane,
        TitulVod::Serial(s) => s.zmenene,
    }
}

fn pozadie(d: &DetailTitulu) -> Option<&str> {
    match d {
        DetailTitulu::Film(f) => f.pozadie.as_deref(),
        DetailTitulu::Serial(s) => s.info.pozadie.as_deref(),
    }
}

fn cislo(v: Option<impl Into<i64>>) -> Json {
    v.map_or(Json::Null, |x| x.into().into())
}

fn desatinne(v: Option<f64>) -> Json {
    v.map_or(Json::Null, |x| super::most::desatinne(x as f32))
}

fn stavy_json(v: &mut Vec<(&str, Json)>, s: &StavVPrograme, stiahnute: bool) {
    v.push(("stiahnute", (s.stiahnute || stiahnute).into()));
    v.push(("stiahnute_inde", s.stiahnute_inde.into()));
    v.push(("pozrete", s.pozrete.into()));
    v.push(("chcem", s.chcem.into()));
    v.push(("rozpozerane", desatinne(s.rozpozerane)));
}

/// Titul ako relácia, podľa ktorej sa hľadá stav (stiahnuté, pozreté, chcem).
fn ako_relacia(druh: DruhVod, nazov: &str, rok: Option<u32>, tmdb: Option<&str>) -> Relacia {
    let (d, predpona) = match druh {
        DruhVod::Filmy => (Druh::Film, "movie"),
        DruhVod::Serialy => (Druh::Serial, "tv"),
    };
    Relacia {
        rok: rok.and_then(|r| i32::try_from(r).ok()),
        tmdb: tmdb
            .and_then(|t| t.trim().parse::<u64>().ok())
            .filter(|t| *t > 0)
            .map(|t| format!("{predpona}/{t}")),
        ..Relacia::nova("", "", 0, 0, nazov, d)
    }
}

impl Riadenie {
    pub(super) fn prikaz_filmov(&mut self, prikaz: &str, j: &Json) -> Vysledok {
        if self.ucet.is_none() {
            return Err("Najprv pridaj IPTV.".into());
        }
        let text = |k: &str| j.kluc(k).and_then(Json::text).unwrap_or_default();
        let ano = |k: &str| j.kluc(k).and_then(Json::logicka);
        let cele = |k: &str| j.kluc(k).and_then(Json::cele).and_then(|x| usize::try_from(x).ok());
        let znova = ano("znova").unwrap_or(false);
        let druh = || match text("druh").as_str() {
            "film" => Ok(DruhVod::Filmy),
            "serial" => Ok(DruhVod::Serialy),
            _ => Err("neznámy druh".to_string()),
        };
        let kluc = || Kluc::citaj(&text("kluc")).ok_or_else(|| "neznámy titul".to_string());
        let titul = || match kluc()? {
            Kluc::Titul(d, id) => Ok((d, id)),
            _ => Err("neznámy titul".to_string()),
        };
        match prikaz {
            "vod_kategorie" => Ok(self.kategorie_vod(druh()?, znova)),
            "vod_zoznam" => {
                let v = Vyber {
                    druh: druh()?,
                    kategoria: Some(text("kategoria")).filter(|k| !k.is_empty()),
                    moje: match text("moje").as_str() {
                        "" => None,
                        "oblubene" => Some(Moje::Oblubene),
                        "chcem" => Some(Moje::Chcem),
                        "rozpozerane" => Some(Moje::Rozpozerane),
                        "historia" => Some(Moje::Historia),
                        _ => return Err("neznámy výber".into()),
                    },
                    hladat: text("hladat").trim().to_string(),
                    radenie: text("radenie"),
                };
                let pocet = cele("pocet").unwrap_or(NAJVIAC_NARAZ).min(NAJVIAC_NARAZ);
                self.zoznam_vod(v, cele("od").unwrap_or(0), pocet, znova)
            }
            "plagaty" => {
                let kluce = j.kluc("kluce").map(Json::prvky).unwrap_or_default();
                Ok(self.plagaty_vod(kluce.into_iter().filter_map(Json::text).collect()))
            }
            "vod_detail" => titul().and_then(|(d, id)| self.detail_vod_json(d, id, znova)),
            "vod_pozadie" => titul().map(|(d, id)| self.pozadie_vod(d, id)),
            "vod_oznac" => self.oznac_vod(&kluc()?, &text("co"), ano("ano").unwrap_or(false)),
            "vod_stiahni" if ano("ano") == Some(false) => self.odober_vod(&kluc()?),
            "vod_stiahni" => self.stiahni_vod(&kluc()?),
            _ => Err("neznámy príkaz".into()),
        }
    }

    /// Kategórie sa pýtajú na pozadí hneď po staniciach, aby rozhranie vedelo, či účet filmy a seriály má.
    pub(super) fn ziadaj_kategorie_vod(&mut self) {
        if self.vod_udaje.is_none() && !std::mem::replace(&mut self.vod_caka, true) {
            self.filmy.chyba_kategorii = None;
            self.pracovnik.poziadaj(Poziadavka::KategorieVod);
        }
    }

    /// Účet má filmy alebo seriály.
    pub(super) fn ma_vod(&self) -> bool {
        self.filmy.chyba()
            || self
                .vod_udaje
                .as_ref()
                .is_some_and(|u| !u.kategorie_filmov.is_empty() || !u.kategorie_serialov.is_empty())
    }

    fn kategorie_vod(&mut self, druh: DruhVod, znova: bool) -> Json {
        if znova || !self.filmy.chyba() {
            self.ziadaj_kategorie_vod();
        }
        let chcem = self.oznacene_vod(druh, Moje::Chcem).len();
        let rozpozerane = self.oznacene_vod(druh, Moje::Rozpozerane).len();
        let oblubene = self.oznacene_vod(druh, Moje::Oblubene).len();
        let zoznam = self.filmy.hotovy(druh, None);
        // počty sú známe, až keď je zoznam všetkých titulov
        let pocty = zoznam.map(|z| &z.pocty).filter(|p| !p.is_empty());
        let kategorie = self.vod_udaje.iter().flat_map(|u| match druh {
            DruhVod::Filmy => &u.kategorie_filmov,
            DruhVod::Serialy => &u.kategorie_serialov,
        });
        let kategorie = kategorie.filter_map(|k| {
            let pocet = pocty.map(|p| p.get(&k.id).copied().unwrap_or(0));
            (pocet != Some(0)).then(|| {
                obj(vec![
                    ("id", k.id.as_str().into()),
                    ("meno", k.meno.as_str().into()),
                    ("pocet", pocet.map_or(Json::Null, Json::from)),
                ])
            })
        });
        let caka = self.vod_caka || self.filmy.caka_zoznam(druh, &None);
        obj(vec![
            ("nacitava", caka.into()),
            ("vsetky", (zoznam.map_or(0, |z| z.ids.len()) as u64).into()),
            ("kategorie", Json::Pole(kategorie.collect())),
            ("oblubene", (oblubene as u64).into()),
            ("chcem", (chcem as u64).into()),
            ("rozpozerane", (rozpozerane as u64).into()),
        ])
    }

    /// Z ktorého zoznamu služby sa vyberá: `None` = ešte sa načítava.
    fn zdroj_vod(&mut self, v: &Vyber, znova: bool) -> Result<Option<Option<String>>, String> {
        let mut kluce = vec![None];
        // zoznam jednej kategórie len vtedy, keď služba celý nedá alebo v ňom kategórie neuvádza
        kluce.extend(v.kategoria.clone().map(Some));
        let mut chyba = String::new();
        for k in kluce {
            match self.filmy.zoznamy.get(&(v.druh, k.clone())) {
                Some(Stav::Hotove(z)) if k.is_none() && v.kategoria.is_some() && z.pocty.is_empty() => {}
                Some(Stav::Hotove(_)) => return Ok(Some(k)),
                Some(Stav::Zadane) => return Ok(None),
                Some(Stav::Chyba(e)) if !znova => chyba = e.clone(),
                _ => {
                    self.filmy.zoznamy.insert((v.druh, k.clone()), Stav::Zadane);
                    self.pracovnik.poziadaj(Poziadavka::Polozky {
                        druh: v.druh,
                        kategoria: k,
                        oblubene: None,
                    });
                    return Ok(None);
                }
            }
        }
        Err(chyba)
    }

    fn zoznam_vod(&mut self, v: Vyber, od: usize, pocet: usize, znova: bool) -> Vysledok {
        let Some(zdroj) = self.zdroj_vod(&v, znova)? else {
            return Ok(obj(vec![
                ("nacitava", true.into()),
                ("celkom", 0u64.into()),
                ("polozky", Json::Pole(Vec::new())),
            ]));
        };
        // označenia sa menia, preto sa ich zoznamy skladajú vždy znova
        let hotovy = self.filmy.vyber.take().filter(|x| x.0 == v && v.moje.is_none());
        let ids = hotovy.map_or_else(|| self.vyber_vod(&v, zdroj.as_deref()), |x| x.1);
        let strana: Vec<u64> = ids.iter().skip(od).take(pocet).copied().collect();
        let celkom = ids.len() as u64;
        let prace = self.prace_vod();
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let polozka = |id: &u64| self.polozka_vod_json(v.druh, *id, &prace, &mut hladac).map(obj);
        let polozky = strana.iter().filter_map(polozka).collect();
        self.v_kinovni = hladac;
        let mut o =
            vec![("nacitava", false.into()), ("celkom", celkom.into()), ("polozky", Json::Pole(polozky))];
        if od == 0 && v.radenie.starts_with("nazov") {
            o.push(("pismena", self.pismena_vod(v.druh, &ids)));
        }
        self.filmy.vyber = Some((v, ids));
        Ok(obj(o))
    }

    /// Začiatočné písmená zoznamu podľa názvu a miesto, kde ktoré začína; všetko okrem A – Z je pod #.
    fn pismena_vod(&self, druh: DruhVod, ids: &[u64]) -> Json {
        let (mut pismena, mut boli) = (Vec::new(), Vec::new());
        for (i, id) in ids.iter().enumerate() {
            let Some(t) = self.tituly.get(&(druh, *id)) else { continue };
            let prve = bez_diakritiky(&nazov_titulu(t.meno(), None).0).chars().next();
            let p = prve.filter(char::is_ascii_alphabetic).map_or('#', |c| c.to_ascii_uppercase());
            if !boli.contains(&p) {
                boli.push(p);
                pismena.push(Json::Pole(vec![p.to_string().into(), (i as u64).into()]));
            }
        }
        Json::Pole(pismena)
    }

    /// Čísla titulov, ktoré si človek označil. Chcem vidieť a rozpozerané sa hľadajú medzi všetkými titulmi, preto sa
    /// výsledok pamätá, kým sa stavy nezmenia.
    fn oznacene_vod(&mut self, druh: DruhVod, co: Moje) -> Vec<u64> {
        let Some(z) = self.filmy.hotovy(druh, None) else { return Vec::new() };
        let ma = |id: &u64| self.tituly.contains_key(&(druh, *id));
        match co {
            Moje::Oblubene => return self.oblubene.ids(druh).into_iter().filter(ma).collect(),
            Moje::Historia => {
                let v = self.historia(if druh == DruhVod::Filmy { 'f' } else { 's' });
                return v.iter().filter_map(|k| k[1..].parse().ok()).filter(ma).collect();
            }
            Moje::Chcem | Moje::Rozpozerane => {}
        }
        let platne = self.tituly_stav.spojenie();
        let pamat = |f: &Filmy| match co {
            Moje::Chcem => f.chcem.get(&druh).filter(|x| x.0 == platne).map(|x| x.1.clone()),
            _ => f.rozpozerane.get(&druh).filter(|x| x.0 == platne).map(|x| x.1.clone()),
        };
        if let Some(v) = pamat(&self.filmy) {
            return v;
        }
        let (mut chcem, mut rozpozerane) = (Vec::new(), Vec::new());
        for id in &z.ids {
            let s = self.stav_vod(druh, *id);
            if s.chcem {
                chcem.push(*id);
            }
            if s.rozpozerane.is_some() {
                rozpozerane.push(*id);
            }
        }
        self.filmy.chcem.insert(druh, (platne, chcem));
        self.filmy.rozpozerane.insert(druh, (platne, rozpozerane));
        pamat(&self.filmy).unwrap_or_default()
    }

    /// Čísla titulov podľa výberu, hľadania a radenia.
    fn vyber_vod(&mut self, v: &Vyber, zdroj: Option<&str>) -> Vec<u64> {
        let mut ids = match v.moje {
            Some(m) => self.oznacene_vod(v.druh, m),
            None => self.filmy.hotovy(v.druh, zdroj).map(|z| z.ids.clone()).unwrap_or_default(),
        };
        let titul = |id: &u64| self.tituly.get(&(v.druh, *id));
        if let (Some(k), None) = (&v.kategoria, zdroj) {
            ids.retain(|id| titul(id).is_some_and(|t| t.kategorie().contains(k)));
        }
        let slova: Vec<String> = bez_diakritiky(&v.hladat).split_whitespace().map(String::from).collect();
        if !slova.is_empty() {
            // pôvodný názov je známy len pri titule, ktorého podrobnosti už prišli
            let povodny = |id: &u64| match self.filmy.detail(v.druh, *id) {
                Some(DetailTitulu::Film(f)) => f.povodny.as_deref(),
                _ => None,
            };
            ids.retain(|id| {
                let mut m = titul(id).map(|t| bez_diakritiky(t.meno())).unwrap_or_default();
                if let Some(p) = povodny(id) {
                    m.push(' ');
                    m.push_str(&bez_diakritiky(p));
                }
                slova.iter().all(|s| m.contains(s.as_str()))
            });
        }
        let nazov = |id: &u64| titul(id).map(|t| bez_diakritiky(&nazov_titulu(t.meno(), None).0));
        // pomlčka na konci radenie obráti; tituly, pri ktorých údaj chýba, sú aj tak až na konci
        let (radenie, naopak) =
            v.radenie.strip_suffix('-').map_or((v.radenie.as_str(), false), |r| (r, true));
        let cislo = |c: Option<u32>| (c.is_none(), c.map(|c| if naopak { c } else { u32::MAX - c }));
        match radenie {
            "nazov" => ids.sort_by_cached_key(nazov),
            // bez času sú novšie tie s vyšším číslom
            "pridane" => ids.sort_by_key(|id| Reverse((titul(id).and_then(pridane), *id))),
            "rok" => {
                ids.sort_by_cached_key(|id| cislo(titul(id).and_then(|t| nazov_titulu(t.meno(), t.rok()).1)));
            }
            "hodnotenie" => {
                ids.sort_by_key(|id| cislo(titul(id).and_then(hodnotenie).map(|h| (h * 100.0) as u32)))
            }
            _ => {}
        }
        if naopak && matches!(radenie, "nazov" | "pridane") {
            ids.reverse();
        }
        ids
    }

    fn prace_vod(&self) -> Prace {
        Prace { front: self.navrh.iter().map(|p| p.zaznam.kluc()).collect(), ulohy: self.stavy_stahovania() }
    }

    pub(super) fn relacia_vod(&self, druh: DruhVod, id: u64) -> Option<Relacia> {
        let t = self.tituly.get(&(druh, id))?;
        let (nazov, rok) = nazov_titulu(t.meno(), t.rok());
        let rok = rok.or_else(|| self.filmy.detail(druh, id).and_then(|d| udaje::udaje_detailu(d).rok));
        let tmdb = match t {
            TitulVod::Film(f) => f.tmdb.as_deref(),
            TitulVod::Serial(s) => s.tmdb.as_deref(),
        };
        Some(ako_relacia(druh, &nazov, rok, tmdb))
    }

    fn stav_vod(&self, druh: DruhVod, id: u64) -> StavVPrograme {
        self.relacia_vod(druh, id).map(|r| self.tituly_stav.stav(&r)).unwrap_or_default()
    }

    /// Údaje titulu spoločné pre zoznam aj detail.
    fn polozka_vod_json(
        &self,
        druh: DruhVod,
        id: u64,
        prace: &Prace,
        hladac: &mut Hladac,
    ) -> Option<Vec<(&'static str, Json)>> {
        let t = self.tituly.get(&(druh, id));
        let d = self.filmy.detail(druh, id);
        let u = d.map(udaje::udaje_detailu);
        let r = self.relacia_vod(druh, id).or_else(|| d.map(relacia_detailu))?;
        let kinovna = hladac.najdi(&r, self.nastavenia.kinovna()).map(slovo_kinovny);
        let zaner = u.as_ref().and_then(|u| u.zaner.as_deref()).or(match t {
            Some(TitulVod::Serial(s)) => s.zaner.as_deref(),
            _ => None,
        });
        let znamka = t.and_then(hodnotenie).or(u.as_ref().and_then(|u| u.hodnotenie).map(f64::from));
        let plagat = t.and_then(TitulVod::plagat).or(d.and_then(udaje::plagat_detailu)).is_some();
        let plan = plan_titulu(druh, id);
        let mut v = vec![
            ("kluc", kluc_titulu(druh, id).into()),
            ("druh", if druh == DruhVod::Filmy { "film" } else { "serial" }.into()),
            ("nazov", r.nazov.as_str().into()),
            ("rok", cislo(r.rok)),
            ("zaner", volitelny(zaner)),
            ("hodnotenie", desatinne(znamka)),
            ("plagat", plagat.into()),
            ("oblubene", self.oblubene.tituly.contains(&(druh, id)).into()),
            ("kinovna", volitelny(kinovna)),
        ];
        prace.pridaj(&mut v, &plan);
        stavy_json(&mut v, &self.tituly_stav.stav(&r), self.tituly_stav.stiahnuta(&plan));
        Some(v)
    }

    /// Adresa obrázka vo veľkosti na obrazovku: plagát titulu alebo záber dielu.
    fn obrazok_vod(&self, kluc: &Kluc) -> Option<ZiadostObrazka> {
        let (adresa, velkost, kluc) = match kluc {
            Kluc::Titul(druh, id) => {
                let zoznam = self.tituly.get(&(*druh, *id)).and_then(TitulVod::plagat);
                let detail = || self.filmy.detail(*druh, *id).and_then(udaje::plagat_detailu);
                (zoznam.or_else(detail)?, "w342", KlucObrazka::Plagat(*druh, *id))
            }
            Kluc::Diel(s, id) => {
                let DetailTitulu::Serial(d) = self.filmy.detail(DruhVod::Serialy, *s)? else { return None };
                let diel = d.diely.iter().find(|d| d.id == *id)?;
                (diel.obrazok.as_deref()?, "w300", KlucObrazka::Detail(DruhVod::Serialy, *s))
            }
            Kluc::Seria(..) => return None,
        };
        Some(ZiadostObrazka { kluc, adresa: primerany_obrazok(adresa, velkost), sirka: 0 })
    }

    /// Obrázky, ktoré sú na disku; ostatné sa začnú sťahovať. Nahradia predošlý zoznam, takže čo už nevidno, sa
    /// nesťahuje.
    fn plagaty_vod(&mut self, kluce: Vec<String>) -> Json {
        let (mut hotove, mut chybaju) = (Vec::new(), Vec::new());
        for k in kluce.into_iter().take(4 * NAJVIAC_NARAZ) {
            let Some(z) = Kluc::citaj(&k).and_then(|k| self.obrazok_vod(&k)) else { continue };
            match self.obrazok_z_disku(&z) {
                Ok(Some(d)) => hotove.push((k, Json::from(d))),
                Ok(None) => {}
                Err(()) => chybaju.push(z),
            }
        }
        chybaju.extend(self.filmy.pozadie.clone().filter(|z| self.obrazok_z_disku(z).is_err()));
        self.pracovnik.nastav_obrazky(chybaju);
        Json::Objekt(hotove)
    }

    /// `Err` = na disku ešte nie je, `Ok(None)` = súbor nie je obrázok.
    pub(super) fn obrazok_z_disku(&self, z: &ZiadostObrazka) -> Result<Option<String>, ()> {
        let subor = subor_obrazka(&self.priecinok.join("pamat").join("obrazky"), &z.adresa);
        std::fs::read(&subor).map(|b| adresa_obrazka(&b)).map_err(|_| ())
    }

    fn pozadie_vod(&mut self, druh: DruhVod, id: u64) -> Json {
        let adresa = self.filmy.detail(druh, id).and_then(pozadie);
        let z = adresa.map(|a| ZiadostObrazka {
            kluc: KlucObrazka::Detail(druh, id),
            adresa: primerany_obrazok(a, "w1280"),
            sirka: 0,
        });
        let obrazok = match &z {
            None => Ok(None),
            Some(z) => self.obrazok_z_disku(z),
        };
        if let (Err(()), Some(z)) = (&obrazok, &z) {
            self.pracovnik.pridaj_obrazky(vec![z.clone()]);
        }
        self.filmy.pozadie = z.filter(|_| obrazok.is_err());
        obj(vec![
            ("nacitava", obrazok.is_err().into()),
            ("obrazok", volitelny(obrazok.ok().flatten().as_deref())),
        ])
    }

    fn detail_vod_json(&mut self, druh: DruhVod, id: u64, znova: bool) -> Vysledok {
        match self.filmy.detaily.get(&(druh, id)) {
            Some(Stav::Hotove(_)) => {}
            Some(Stav::Zadane) => return Ok(obj(vec![("nacitava", true.into())])),
            Some(Stav::Chyba(e)) if !znova => return Err(e.clone()),
            _ => {
                self.filmy.detaily.insert((druh, id), Stav::Zadane);
                self.pracovnik.poziadaj(Poziadavka::Detail(druh, id));
                return Ok(obj(vec![("nacitava", true.into())]));
            }
        }
        let mut hladac = std::mem::take(&mut self.v_kinovni);
        hladac.obnov(&self.kinovna.stav());
        let prace = self.prace_vod();
        let zle = || "titul v zozname už nie je".to_string();
        let polozka = self.polozka_vod_json(druh, id, &prace, &mut hladac);
        self.v_kinovni = hladac;
        let mut v = polozka.ok_or_else(zle)?;
        let d = self.filmy.detail(druh, id).ok_or_else(zle)?;
        let u = udaje::udaje_detailu(d);
        let (povodny, dlzka, krajina, serie) = match d {
            DetailTitulu::Film(f) => (f.povodny.as_deref(), f.trvanie_s, f.krajina.as_deref(), Vec::new()),
            DetailTitulu::Serial(s) => {
                let r = self.relacia_vod(druh, id).unwrap_or_else(|| relacia_detailu(d));
                let serie = s.serie().into_iter().map(|n| self.seria_json(id, n, s, &r, &prace));
                (None, None, None, serie.collect())
            }
        };
        v.extend([
            ("nacitava", false.into()),
            ("povodny", volitelny(povodny)),
            ("opis", volitelny(u.popis.as_deref())),
            ("dlzka_s", cislo(dlzka)),
            ("krajina", volitelny(krajina)),
            ("rezia", volitelny(u.reziser.as_deref())),
            ("herci", mena(u.herci.as_deref())),
            ("pozadie", pozadie(d).is_some().into()),
            ("serie", Json::Pole(serie)),
        ]);
        Ok(obj(v))
    }

    fn seria_json(&self, serial: u64, n: u32, s: &Diely, r: &Relacia, prace: &Prace) -> Json {
        let diely = s.diely.iter().filter(|d| d.sezona == n).enumerate().map(|(i, d)| {
            let plan = plan_dielu(d);
            let mut v = vec![
                ("kluc", format!("d{serial}.{}", d.id).into()),
                ("cislo", u64::from(d.cislo.unwrap_or(i as u32 + 1)).into()),
                ("nazov", volitelny(Some(d.meno.trim()).filter(|m| !m.is_empty()))),
                ("dlzka_s", cislo(d.trvanie_s)),
                ("opis", volitelny(d.popis.as_deref())),
                ("obrazok", d.obrazok.is_some().into()),
            ];
            prace.pridaj(&mut v, &plan);
            stavy_json(&mut v, &self.stav_dielu(r, d), self.tituly_stav.stiahnuta(&plan));
            obj(v)
        });
        obj(vec![
            ("kluc", format!("r{serial}.{n}").into()),
            ("cislo", n.into()),
            ("diely", Json::Pole(diely.collect())),
        ])
    }

    fn stav_dielu(&self, serial: &Relacia, d: &DielXtream) -> StavVPrograme {
        relacia_dielu(serial, d).map(|r| self.tituly_stav.stav(&r)).unwrap_or_default()
    }

    fn oznac_vod(&mut self, kluc: &Kluc, co: &str, ano: bool) -> Vysledok {
        if let (Kluc::Titul(druh, id), "oblubene") = (kluc, co) {
            self.oblubene.titul(*druh, *id, ano);
            self.oblubene
                .uloz(&self.priecinok)
                .map_err(|e| format!("Obľúbené sa nepodarilo uložiť ({e})."))?;
            return Ok(Json::Null);
        }
        let co = match co {
            "pozrete" => Oznacenie::Pozrete,
            "chcem" => Oznacenie::Chcem,
            _ => return Err("neznáme označenie".into()),
        };
        let serial = |r: &Riadenie, id: u64| {
            let d = r.filmy.detail(DruhVod::Serialy, id)?;
            let DetailTitulu::Serial(s) = d else { return None };
            Some((r.relacia_vod(DruhVod::Serialy, id).unwrap_or_else(|| relacia_detailu(d)), s.diely.clone()))
        };
        let zle = || "titul v zozname už nie je".to_string();
        let relacie = match kluc {
            Kluc::Titul(druh, id) => {
                let z_detailu = || serial(self, *id).map(|x| x.0);
                vec![self.relacia_vod(*druh, *id).or_else(z_detailu).ok_or_else(zle)?]
            }
            Kluc::Diel(s, id) => {
                let (r, diely) = serial(self, *s).ok_or_else(zle)?;
                let d = diely.iter().find(|d| d.id == *id).ok_or_else(zle)?;
                vec![
                    relacia_dielu(&r, d)
                        .ok_or("Služba pri tomto dieli neuvádza číslo, preto sa nedá označiť.")?,
                ]
            }
            Kluc::Seria(s, n) => {
                let (r, diely) = serial(self, *s).ok_or_else(zle)?;
                diely.iter().filter(|d| d.sezona == *n).filter_map(|d| relacia_dielu(&r, d)).collect()
            }
        };
        // bez roka aj čísla TMDB by sa označenie nedalo k titulu priradiť
        if relacie.iter().any(|r| r.rok.is_none() && r.tmdb.is_none()) {
            return Err("Služba pri tomto titule neuvádza rok, preto sa nedá spoľahlivo označiť.".into());
        }
        let teraz = self.teraz();
        for r in &relacie {
            self.tituly_stav.oznac(r, co, ano, teraz);
        }
        self.obnov_tituly();
        Ok(Json::Null)
    }

    pub(super) fn film_vod(&self, id: u64) -> Result<FilmXtream, String> {
        match (self.filmy.detail(DruhVod::Filmy, id), self.tituly.get(&(DruhVod::Filmy, id))) {
            (Some(DetailTitulu::Film(f)), _) => {
                let Film { film, .. } = &**f;
                Ok(film.clone())
            }
            (_, Some(TitulVod::Film(f))) => Ok(f.clone()),
            _ => Err("film v zozname už nie je".into()),
        }
    }

    /// Diely, ktoré kľúč označuje, a meno seriálu.
    pub(super) fn diely_vod(&self, kluc: &Kluc) -> Result<(String, Vec<DielXtream>), String> {
        let (Kluc::Titul(_, s) | Kluc::Diel(s, _) | Kluc::Seria(s, _)) = kluc;
        let Some(DetailTitulu::Serial(d)) = self.filmy.detail(DruhVod::Serialy, *s) else {
            return Err("Najprv otvor seriál, aby program poznal jeho diely.".into());
        };
        let patri = |x: &&DielXtream| match kluc {
            Kluc::Diel(_, id) => x.id == *id,
            Kluc::Seria(_, n) => x.sezona == *n,
            Kluc::Titul(..) => true,
        };
        Ok((d.serial.clone(), d.diely.iter().filter(patri).cloned().collect()))
    }

    /// Film, diel, séria alebo celý seriál do Na stiahnutie; vráti, koľko položiek pribudlo. Zo série len diely, ktoré
    /// ešte stiahnuté nie sú.
    fn stiahni_vod(&mut self, kluc: &Kluc) -> Vysledok {
        let pridane = if let Kluc::Titul(DruhVod::Filmy, id) = kluc {
            let f = self.film_vod(*id)?;
            usize::from(self.zarad_film(&f))
        } else {
            let (serial, mut diely) = self.diely_vod(kluc)?;
            if !matches!(kluc, Kluc::Diel(..)) {
                let (Kluc::Titul(_, id) | Kluc::Diel(id, _) | Kluc::Seria(id, _)) = kluc;
                let r = self.relacia_vod(DruhVod::Serialy, *id);
                diely.retain(|d| {
                    let zname = r.as_ref().is_some_and(|r| self.stav_dielu(r, d).stiahnute);
                    !zname && !self.tituly_stav.stiahnuta(&plan_dielu(d))
                });
            }
            diely.iter().filter(|x| self.zarad_diel_ticho(&serial, x)).count()
        };
        // čo sa stalo, povie rozhranie pri tlačidle
        self.hlasenie = (pridane == 0).then(|| "Už je v Na stiahnutie alebo v Sťahovaní.".into());
        self.zmena = true;
        Ok((pridane as u64).into())
    }

    fn odober_vod(&mut self, kluc: &Kluc) -> Vysledok {
        let plany: Vec<String> = match kluc {
            Kluc::Titul(DruhVod::Filmy, id) => vec![plan_titulu(DruhVod::Filmy, *id)],
            _ => self.diely_vod(kluc)?.1.iter().map(plan_dielu).collect(),
        };
        for p in plany {
            if let Some(i) = self.navrh.iter().position(|x| x.zaznam.kluc() == p) {
                self.akcia_navrhu(i + 1, AkciaStahovania::Odobrat);
            }
        }
        self.hlasenie = None;
        Ok(Json::Null)
    }
}

pub(super) fn plan_dielu(d: &DielXtream) -> String {
    format!("vod:diel:{}", d.id)
}

/// Titul, ktorý v zoznamoch nie je, podľa jeho detailu.
fn relacia_detailu(d: &DetailTitulu) -> Relacia {
    let u = udaje::udaje_detailu(d);
    let (nazov, rok) = nazov_titulu(&u.nazov, u.rok);
    let (druh, tmdb) = match d {
        DetailTitulu::Film(f) => (DruhVod::Filmy, f.film.tmdb.as_deref()),
        DetailTitulu::Serial(s) => (DruhVod::Serialy, s.info.tmdb.as_deref()),
    };
    ako_relacia(druh, &nazov, rok, tmdb)
}

/// Diel ako relácia; bez čísla by platil za celý seriál, preto `None`.
pub(super) fn relacia_dielu(serial: &Relacia, d: &DielXtream) -> Option<Relacia> {
    d.cislo.map(|c| Relacia { seria: Some(d.sezona), cast: Some(c), ..serial.clone() })
}
