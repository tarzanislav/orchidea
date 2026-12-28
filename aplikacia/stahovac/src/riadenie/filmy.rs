//! **Filmy a seriály z IPTV pre nové rozhranie**: kategórie, zoznam po stranách s hľadaním a radením, plagáty, detail,
//! označenia a pridanie do Na stiahnutie. Zoznamy a detaily berie [`crate::pracovnik`] (pamäť na disku 12 h).
//!
//! Každá odpoveď má `stav`: `nacitava` (rozhranie sa po udalosti spýta znova), `hotovo` alebo `chyba` s vetou pre
//! človeka; po chybe sa server znova pýta, až keď príkaz nesie `znova`.
//!
//! Kľúče: `f<id>` film, `s<id>` seriál, `d<seriál>.<diel>` diel, `r<seriál>.<číslo>` celá séria. Adresa ani účet sa
//! nikdy nevracajú.

use super::Riadenie;
use super::most::{adresa_obrazka, obj, volitelny};
use super::udaje;
use crate::katalog::{Diely, Film};
use crate::pracovnik::{DetailTitulu, KlucObrazka, Poziadavka, TitulVod, ZiadostObrazka, subor_obrazka};
use crate::rozhranie::text_chyby;
use crate::tituly::Oznacenie;
use lyra_iptv::{Chyba, DielXtream, bez_diakritiky};
use lyra_stiahnutie::kniznica::{bez_znaciek_poskytovatela, nazov_a_rok};
use orchidea_media::json::Json;
use orchidea_tv::iptv::DruhVod;
use orchidea_tvprogram::stav_titulov::StavVPrograme;
use orchidea_tvprogram::{Druh, Relacia};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Najviac položiek v jednej odpovedi.
const NAJVIAC_NARAZ: usize = 60;
/// Koľko otvorených detailov sa pamätá.
const NAJVIAC_DETAILOV: usize = 30;
const SIRKA_PLAGATU: usize = 240;
const SIRKA_POZADIA: usize = 960;
/// Vlastné kategórie; ostatné majú označenie zo služby.
const VSETKO: &str = "@vsetko";
const OBLUBENE: &str = "@oblubene";
const CHCEM: &str = "@chcem";

type Vysledok = Result<Json, String>;

#[derive(Debug)]
enum Stav<T> {
    Zadane,
    Hotove(T),
    Chyba(String),
}

/// Zoradený a vyhľadaný zoznam; ďalšie strany z neho len berú.
#[derive(Debug, PartialEq, Eq)]
struct Vyber {
    druh: DruhVod,
    kategoria: String,
    hladat: String,
    radenie: String,
    ids: Vec<u64>,
}

#[derive(Debug, Default)]
pub(super) struct Filmy {
    /// čísla titulov kategórie v poradí služby (`None` = všetky)
    zoznamy: BTreeMap<(DruhVod, Option<String>), Stav<Vec<u64>>>,
    detaily: BTreeMap<(DruhVod, u64), Stav<DetailTitulu>>,
    poradie_detailov: Vec<(DruhVod, u64)>,
    vyber: Option<Vyber>,
    pub(super) chyba_kategorii: Option<String>,
}

impl Filmy {
    pub fn caka_zoznam(&self, druh: DruhVod, kategoria: &Option<String>) -> bool {
        matches!(self.zoznamy.get(&(druh, kategoria.clone())), Some(Stav::Zadane))
    }

    pub fn zoznam_prisiel(&mut self, druh: DruhVod, kategoria: Option<String>, r: Result<Vec<u64>, Chyba>) {
        let s = r.map_or_else(|e| Stav::Chyba(text_chyby(&e)), Stav::Hotove);
        self.zoznamy.insert((druh, kategoria), s);
        self.vyber = None;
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

    fn detail(&self, druh: DruhVod, id: u64) -> Option<&DetailTitulu> {
        match self.detaily.get(&(druh, id)) {
            Some(Stav::Hotove(d)) => Some(d),
            _ => None,
        }
    }
}

/// Čo príkaz označuje.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kluc {
    Titul(DruhVod, u64),
    Diel(u64, String),
    Seria(u64, u32),
}

impl Kluc {
    fn citaj(t: &str) -> Option<Kluc> {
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
fn nazov_titulu(meno: &str, rok: Option<u32>) -> (String, Option<u32>) {
    let (nazov, z_mena) = nazov_a_rok(&bez_znaciek_poskytovatela(meno));
    (nazov, rok.or(z_mena))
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

fn hotovo(mut v: Vec<(&str, Json)>) -> Json {
    v.insert(0, ("stav", "hotovo".into()));
    obj(v)
}

fn nehotovo(chyba: Option<&str>) -> Json {
    let stav = if chyba.is_some() { "chyba" } else { "nacitava" };
    obj(vec![("stav", stav.into()), ("chyba", volitelny(chyba))])
}

fn stavy_json(v: &mut Vec<(&str, Json)>, s: &StavVPrograme) {
    v.push(("stiahnute", s.stiahnute.into()));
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
        let ano = |k: &str| j.kluc(k).and_then(Json::logicka).unwrap_or(false);
        let cele = |k: &str| j.kluc(k).and_then(Json::cele).and_then(|x| usize::try_from(x).ok());
        let druh = || match text("druh").as_str() {
            "film" => Ok(DruhVod::Filmy),
            "serial" => Ok(DruhVod::Serialy),
            _ => Err("neznámy druh".to_string()),
        };
        let kluc = || Kluc::citaj(&text("kluc")).ok_or_else(|| "neznámy titul".to_string());
        match prikaz {
            "vod_kategorie" => Ok(self.kategorie_vod(druh()?, ano("znova"))),
            "vod_zoznam" => {
                let v = Vyber {
                    druh: druh()?,
                    kategoria: Some(text("kategoria")).filter(|k| !k.is_empty()).unwrap_or(VSETKO.into()),
                    hladat: text("hladat").trim().to_string(),
                    radenie: text("radenie"),
                    ids: Vec::new(),
                };
                let pocet = cele("pocet").unwrap_or(NAJVIAC_NARAZ).min(NAJVIAC_NARAZ);
                Ok(self.zoznam_vod(v, cele("od").unwrap_or(0), pocet, ano("znova")))
            }
            "plagaty" => {
                let kluce = j.kluc("kluce").map(Json::prvky).unwrap_or_default();
                Ok(self.plagaty_vod(kluce.into_iter().filter_map(Json::text).collect()))
            }
            "vod_detail" => match kluc()? {
                Kluc::Titul(d, id) => Ok(self.detail_vod_json(d, id, ano("znova"))),
                _ => Err("neznámy titul".into()),
            },
            "vod_oznac" => self.oznac_vod(&kluc()?, &text("co"), ano("ano")),
            "vod_stiahni" => self.stiahni_vod(&kluc()?),
            _ => Err("neznámy príkaz".into()),
        }
    }

    fn kategorie_vod(&mut self, druh: DruhVod, znova: bool) -> Json {
        let Some(u) = &self.vod_udaje else {
            if let Some(e) = self.filmy.chyba_kategorii.as_deref().filter(|_| !znova) {
                return nehotovo(Some(e));
            }
            self.filmy.chyba_kategorii = None;
            if !std::mem::replace(&mut self.vod_caka, true) {
                self.pracovnik.poziadaj(Poziadavka::KategorieVod);
            }
            return nehotovo(None);
        };
        let v = if druh == DruhVod::Filmy { &u.kategorie_filmov } else { &u.kategorie_serialov };
        // počet je známy, len keď sa zoznam kategórie už raz načítal
        let pocet = |k: &str| match self.filmy.zoznamy.get(&(druh, Some(k.to_string()))) {
            Some(Stav::Hotove(v)) => (v.len() as u64).into(),
            _ => Json::Null,
        };
        let v = v.iter().map(|k| {
            obj(vec![("id", k.id.as_str().into()), ("meno", k.meno.as_str().into()), ("pocet", pocet(&k.id))])
        });
        hotovo(vec![("kategorie", Json::Pole(v.collect()))])
    }

    fn zoznam_vod(&mut self, mut v: Vyber, od: usize, pocet: usize, znova: bool) -> Json {
        // obľúbené a „chcem vidieť“ sa vyberajú zo všetkých titulov
        let sluzby = Some(v.kategoria.clone()).filter(|k| !k.starts_with('@'));
        let zdroj = (v.druh, sluzby);
        match self.filmy.zoznamy.get(&zdroj) {
            Some(Stav::Hotove(_)) => {}
            Some(Stav::Zadane) => return nehotovo(None),
            Some(Stav::Chyba(e)) if !znova => return nehotovo(Some(e)),
            _ => {
                let (druh, kategoria) = zdroj.clone();
                self.filmy.zoznamy.insert(zdroj, Stav::Zadane);
                self.pracovnik.poziadaj(Poziadavka::Polozky { druh, kategoria, oblubene: None });
                return nehotovo(None);
            }
        }
        // označenia sa menia, preto sa ich kategórie skladajú vždy znova
        let rovnaky = self.filmy.vyber.as_ref().is_some_and(|x| {
            (x.druh, &x.kategoria, &x.hladat, &x.radenie) == (v.druh, &v.kategoria, &v.hladat, &v.radenie)
        });
        if !rovnaky || matches!(v.kategoria.as_str(), OBLUBENE | CHCEM) {
            v.ids = self.vyber_vod(&v);
            self.filmy.vyber = Some(v);
        }
        let Some(v) = &self.filmy.vyber else { return nehotovo(None) };
        let strana: Vec<Json> =
            v.ids.iter().skip(od).take(pocet).filter_map(|id| self.polozka_vod_json(v.druh, *id)).collect();
        hotovo(vec![("celkom", (v.ids.len() as u64).into()), ("polozky", Json::Pole(strana))])
    }

    /// Čísla titulov podľa kategórie, hľadania a radenia.
    fn vyber_vod(&self, v: &Vyber) -> Vec<u64> {
        let sluzby = Some(v.kategoria.clone()).filter(|k| !k.starts_with('@'));
        let Some(Stav::Hotove(ids)) = self.filmy.zoznamy.get(&(v.druh, sluzby)) else { return Vec::new() };
        let titul = |id: &u64| self.tituly.get(&(v.druh, *id));
        let mut ids: Vec<u64> = match v.kategoria.as_str() {
            // v poradí pridania, najnovšie prvé
            OBLUBENE => {
                self.oblubene.ids(v.druh).into_iter().rev().filter(|id| titul(id).is_some()).collect()
            }
            CHCEM => ids.iter().copied().filter(|id| self.stav_vod(v.druh, *id).chcem).collect(),
            _ => ids.clone(),
        };
        let slova: Vec<String> = bez_diakritiky(&v.hladat).split_whitespace().map(String::from).collect();
        if !slova.is_empty() {
            ids.retain(|id| {
                let m = titul(id).map(|t| bez_diakritiky(t.meno())).unwrap_or_default();
                slova.iter().all(|s| m.contains(s.as_str()))
            });
        }
        let nazov = |id: &u64| titul(id).map(|t| bez_diakritiky(&nazov_titulu(t.meno(), None).0));
        match v.radenie.as_str() {
            "nazov" => ids.sort_by_cached_key(nazov),
            // bez času sú novšie tie s vyšším číslom
            "nove" => ids.sort_by_key(|id| Reverse((titul(id).and_then(pridane), *id))),
            "rok" => ids
                .sort_by_cached_key(|id| Reverse(titul(id).and_then(|t| nazov_titulu(t.meno(), t.rok()).1))),
            "hodnotenie" => ids
                .sort_by_key(|id| Reverse(titul(id).and_then(hodnotenie).map_or(0, |h| (h * 100.0) as u32))),
            _ => {}
        }
        ids
    }

    fn relacia_vod(&self, druh: DruhVod, id: u64) -> Option<Relacia> {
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

    fn polozka_vod_json(&self, druh: DruhVod, id: u64) -> Option<Json> {
        let t = self.tituly.get(&(druh, id))?;
        let (nazov, rok) = nazov_titulu(t.meno(), t.rok());
        let mut v = vec![
            ("kluc", kluc_titulu(druh, id).into()),
            ("nazov", nazov.into()),
            ("meno_sluzby", t.meno().into()),
            ("rok", cislo(rok)),
            ("hodnotenie", desatinne(hodnotenie(t))),
            ("plagat", t.plagat().is_some().into()),
            ("oblubene", self.oblubene.tituly.contains(&(druh, id)).into()),
        ];
        stavy_json(&mut v, &self.stav_vod(druh, id));
        Some(obj(v))
    }

    /// Plagáty (kľúč titulu) a pozadia detailu (`pozadie:` a kľúč), ktoré sú na disku; ostatné sa začnú sťahovať.
    /// Nahradia predošlý zoznam, takže čo už nevidno, sa nesťahuje.
    fn plagaty_vod(&mut self, kluce: Vec<String>) -> Json {
        let priecinok = self.priecinok.join("pamat").join("obrazky");
        let (mut hotove, mut chybaju) = (Vec::new(), Vec::new());
        for k in kluce.into_iter().take(2 * NAJVIAC_NARAZ) {
            let na_pozadie = k.strip_prefix("pozadie:");
            let Some(Kluc::Titul(druh, id)) = Kluc::citaj(na_pozadie.unwrap_or(&k)) else { continue };
            let detail = self.filmy.detail(druh, id);
            let zoznam = self.tituly.get(&(druh, id)).and_then(TitulVod::plagat);
            let (adresa, kluc, sirka) = if na_pozadie.is_some() {
                (detail.and_then(pozadie), KlucObrazka::Detail(druh, id), SIRKA_POZADIA)
            } else {
                let plagat = zoznam.or(detail.and_then(udaje::plagat_detailu));
                (plagat, KlucObrazka::Plagat(druh, id), SIRKA_PLAGATU)
            };
            let Some(adresa) = adresa.map(String::from) else { continue };
            let subor = subor_obrazka(&priecinok, &adresa);
            match std::fs::read(&subor).ok().and_then(|b| adresa_obrazka(&b)) {
                Some(d) => hotove.push((k, Json::from(d))),
                None if subor.exists() => {}
                None => chybaju.push(ZiadostObrazka { kluc, adresa, sirka }),
            }
        }
        self.pracovnik.nastav_obrazky(chybaju);
        Json::Objekt(hotove)
    }

    fn detail_vod_json(&mut self, druh: DruhVod, id: u64, znova: bool) -> Json {
        match self.filmy.detaily.get(&(druh, id)) {
            Some(Stav::Hotove(d)) => self.udaje_detailu_json(druh, id, d),
            Some(Stav::Zadane) => nehotovo(None),
            Some(Stav::Chyba(e)) if !znova => nehotovo(Some(e)),
            _ => {
                self.filmy.detaily.insert((druh, id), Stav::Zadane);
                self.pracovnik.poziadaj(Poziadavka::Detail(druh, id));
                nehotovo(None)
            }
        }
    }

    fn udaje_detailu_json(&self, druh: DruhVod, id: u64, d: &DetailTitulu) -> Json {
        let u = udaje::udaje_detailu(d);
        let (nazov, rok) = nazov_titulu(&u.nazov, u.rok);
        let mut v = vec![
            ("kluc", kluc_titulu(druh, id).into()),
            ("nazov", nazov.as_str().into()),
            ("meno_sluzby", u.nazov.as_str().into()),
            ("rok", cislo(rok)),
            ("dlzka_min", cislo(u.trvanie_min)),
            ("zaner", volitelny(u.zaner.as_deref())),
            ("hodnotenie", desatinne(u.hodnotenie.map(f64::from))),
            ("opis", volitelny(u.popis.as_deref())),
            ("rezia", volitelny(u.reziser.as_deref())),
            ("herci", volitelny(u.herci.as_deref())),
            ("plagat", u.plagat.into()),
            ("pozadie", pozadie(d).is_some().into()),
            ("oblubene", self.oblubene.tituly.contains(&(druh, id)).into()),
        ];
        let r = self.relacia_vod(druh, id).unwrap_or_else(|| relacia_detailu(d));
        stavy_json(&mut v, &self.tituly_stav.stav(&r));
        if let DetailTitulu::Film(f) = d {
            v.push(("krajina", volitelny(f.krajina.as_deref())));
            v.push(("v_rade", self.v_navrhu_alebo_rade(&format!("vod:film:{id}")).into()));
        }
        if let DetailTitulu::Serial(s) = d {
            v.push((
                "serie",
                Json::Pole(s.serie().into_iter().map(|n| self.seria_json(id, n, s, &r)).collect()),
            ));
        }
        hotovo(v)
    }

    fn seria_json(&self, serial: u64, n: u32, s: &Diely, r: &Relacia) -> Json {
        let diely = s.diely.iter().filter(|d| d.sezona == n).map(|d| {
            let mut v = vec![
                ("kluc", format!("d{serial}.{}", d.id).into()),
                ("cislo", cislo(d.cislo)),
                ("nazov", d.meno.as_str().into()),
                ("dlzka_min", cislo(d.trvanie_s.map(|x| x.div_ceil(60)))),
                ("opis", volitelny(d.popis.as_deref())),
                ("datum", volitelny(d.datum.as_deref())),
                ("v_rade", self.v_navrhu_alebo_rade(&format!("vod:diel:{}", d.id)).into()),
            ];
            stavy_json(&mut v, &self.tituly_stav.stav(&relacia_dielu(r, d)));
            obj(v)
        });
        obj(vec![
            ("kluc", format!("r{serial}.{n}").into()),
            ("cislo", n.into()),
            ("diely", Json::Pole(diely.collect())),
        ])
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
                diely.iter().filter(|d| d.id == *id).map(|d| relacia_dielu(&r, d)).collect()
            }
            Kluc::Seria(s, n) => {
                let (r, diely) = serial(self, *s).ok_or_else(zle)?;
                diely.iter().filter(|d| d.sezona == *n).map(|d| relacia_dielu(&r, d)).collect()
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

    /// Film, diel, séria alebo celý seriál do Na stiahnutie; vráti, koľko položiek pribudlo.
    fn stiahni_vod(&mut self, kluc: &Kluc) -> Vysledok {
        let pridane = match kluc {
            Kluc::Titul(DruhVod::Filmy, id) => {
                let f =
                    match (self.filmy.detail(DruhVod::Filmy, *id), self.tituly.get(&(DruhVod::Filmy, *id))) {
                        (Some(DetailTitulu::Film(f)), _) => {
                            let Film { film, .. } = &**f;
                            film.clone()
                        }
                        (_, Some(TitulVod::Film(f))) => f.clone(),
                        _ => return Err("film v zozname už nie je".into()),
                    };
                usize::from(self.zarad_film(&f))
            }
            Kluc::Titul(DruhVod::Serialy, s) | Kluc::Diel(s, _) | Kluc::Seria(s, _) => {
                let Some(DetailTitulu::Serial(d)) = self.filmy.detail(DruhVod::Serialy, *s) else {
                    return Err("Najprv otvor seriál, aby program poznal jeho diely.".into());
                };
                let diely: Vec<DielXtream> = d
                    .diely
                    .iter()
                    .filter(|x| match kluc {
                        Kluc::Diel(_, id) => x.id == *id,
                        Kluc::Seria(_, n) => x.sezona == *n,
                        Kluc::Titul(..) => true,
                    })
                    .cloned()
                    .collect();
                let serial = d.serial.clone();
                diely.iter().filter(|x| self.zarad_diel_ticho(&serial, x)).count()
            }
        };
        self.hlasenie = Some(match pridane {
            0 => "Už je v Na stiahnutie alebo v Sťahovaní.".into(),
            1 => "Pridané do Na stiahnutie.".into(),
            n => format!("Pridané do Na stiahnutie: {n} dielov."),
        });
        Ok((pridane as u64).into())
    }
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

fn relacia_dielu(serial: &Relacia, d: &DielXtream) -> Relacia {
    Relacia { seria: Some(d.sezona), cast: d.cislo, ..serial.clone() }
}
