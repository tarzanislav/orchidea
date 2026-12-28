//! **Označené relácie** – základ sekcie „Návrh k stiahnutiu“. Divák v TV programe označí ľubovoľne veľa relácií
//! (žlté tlačidlo, na klávesnici O – [`crate::ovladac`]); označené sa uložia ako text a z nich sa urobí plán
//! sťahovania z archívu stanice ([`lyra_stiahnutie::plan_archivu`]).
//!
//! **Formát súboru** `vyber-relacii.json` je dohodnutý s Večernicou (27. 12. 2026), aby si programy výber
//! vymieňali: `{"format": "vyber-relacii", "verzia": 1, "relacie": [{"stanica", "nazovStanice", "od", "do",
//! "nazov", "epizoda": {"seria", "cast", "nazov"}, "povodny", "rok", "druh", "tmdb", "imdb"}]}`. Povinné sú
//! `stanica`, `od`, `do` a `nazov`; časy sú celé sekundy od 1970 (UTC). ORCHIDEA pridáva nepovinné pole `epg`
//! (identifikátor relácie v programe) – nové pole verziu nemení, iné programy ho preskočia. Súbor vyššej verzie
//! sa odmietne ([`crate::json::ChybaSuboru::NovsiaVerzia`]).
//!
//! Relácia je určená stanicou a začiatkom (rovnaká relácia sa neoznačí dvakrát); poradie je podľa začiatku.
//! Plán vznikne len pre stanicu Xtream s archívom a reláciu, ktorá už skončila a je ešte v archíve – inak dôvod
//! s rovnakými chybami ako `plan_archivu` ([`ChybaOznacenia`]).

use lyra_iptv::{PrihlasenieXtream, StanicaIptv};
use lyra_stiahnutie::{ChybaPlanu, PlanStiahnutia, VolbyArchivu, plan_archivu};
use orchidea_media::json::Json;

use crate::json::{ChybaSuboru, cislo, j_cislo, otvor, text};
use crate::model::{Druh, Relacia};
use crate::zdroje::do_relacie_epg;

/// Formát súboru výberu.
pub const FORMAT_VYBERU: &str = "vyber-relacii";
/// Najvyššia verzia formátu výberu, ktorú poznáme.
pub const VERZIA_VYBERU: u64 = 1;
/// Odporúčané meno súboru.
pub const MENO_SUBORU: &str = "vyber-relacii.json";

/// Epizóda seriálu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Epizoda {
    pub seria: Option<u32>,
    pub cast: Option<u32>,
    /// názov epizódy (podnázov)
    pub nazov: Option<String>,
}

/// Jedna označená relácia.
#[derive(Debug, Clone, PartialEq)]
pub struct OznacenaRelacia {
    /// identifikátor stanice (v ORCHIDEI kľúč stanice IPTV: `x<stream_id>`)
    pub stanica: String,
    /// trvalé označenie stanice z katalógu Večernice (pole `idStanice`, [`crate::stanice`]) – podľa neho sa
    /// stanica nájde aj po zmene zoznamu poskytovateľa
    pub id_stanice: Option<String>,
    pub nazov_stanice: Option<String>,
    pub od: i64,
    pub do_: i64,
    pub nazov: String,
    pub epizoda: Option<Epizoda>,
    pub povodny: Option<String>,
    pub rok: Option<i32>,
    pub druh: Option<Druh>,
    pub tmdb: Option<String>,
    pub imdb: Option<String>,
    /// identifikátor relácie v programe EPG (pole `epg`, len ORCHIDEA)
    pub epg: Option<String>,
}

impl OznacenaRelacia {
    /// Z relácie programu.
    pub fn z_relacie(r: &Relacia, nazov_stanice: Option<&str>) -> OznacenaRelacia {
        let epizoda =
            (r.seria.is_some() || r.cast.is_some() || (r.druh == Druh::Serial && r.podnazov.is_some()))
                .then(|| Epizoda { seria: r.seria, cast: r.cast, nazov: r.podnazov.clone() });
        OznacenaRelacia {
            stanica: r.stanica.clone(),
            id_stanice: None,
            nazov_stanice: nazov_stanice.map(str::to_string),
            od: r.od,
            do_: r.do_,
            nazov: r.nazov.clone(),
            epizoda,
            povodny: r.povodny.clone(),
            rok: r.rok,
            druh: Some(r.druh),
            tmdb: r.tmdb.clone(),
            imdb: r.imdb.clone(),
            epg: Some(r.id.clone()),
        }
    }

    /// Relácia programu (na plán archívu a zobrazenie).
    pub fn na_relaciu(&self) -> Relacia {
        let id = self.epg.clone().unwrap_or_else(|| format!("{}@{}", self.stanica, self.od));
        let mut r = Relacia::nova(
            id,
            &self.stanica,
            self.od,
            self.do_,
            &self.nazov,
            self.druh.unwrap_or(Druh::Zabava),
        );
        r.povodny.clone_from(&self.povodny);
        r.rok = self.rok;
        r.tmdb.clone_from(&self.tmdb);
        r.imdb.clone_from(&self.imdb);
        if let Some(e) = &self.epizoda {
            r.seria = e.seria;
            r.cast = e.cast;
            r.podnazov.clone_from(&e.nazov);
        }
        r
    }

    pub(crate) fn z_json(x: &Json) -> Option<OznacenaRelacia> {
        let stanica = text(x, "stanica")?;
        let nazov = text(x, "nazov")?;
        let (od, do_) = (cislo(x, "od")?.round() as i64, cislo(x, "do")?.round() as i64);
        if do_ <= od {
            return None;
        }
        let epizoda = x.kluc("epizoda").filter(|e| matches!(e, Json::Objekt(_))).map(|e| Epizoda {
            seria: cislo(e, "seria").filter(|v| *v >= 0.0).map(|v| v as u32),
            cast: cislo(e, "cast").filter(|v| *v >= 0.0).map(|v| v as u32),
            nazov: text(e, "nazov"),
        });
        Some(OznacenaRelacia {
            stanica,
            id_stanice: text(x, "idStanice"),
            nazov_stanice: text(x, "nazovStanice"),
            od,
            do_,
            nazov,
            epizoda,
            povodny: text(x, "povodny"),
            rok: cislo(x, "rok").map(|v| v as i32),
            druh: text(x, "druh").and_then(|d| Druh::z_id(&d)),
            tmdb: text(x, "tmdb"),
            imdb: text(x, "imdb"),
            epg: text(x, "epg"),
        })
    }

    fn do_json(&self) -> Json {
        let mut o: Vec<(String, Json)> = vec![("stanica".into(), Json::from(self.stanica.as_str()))];
        let t = |o: &mut Vec<(String, Json)>, k: &str, v: &Option<String>| {
            if let Some(v) = v {
                o.push((k.into(), Json::from(v.as_str())));
            }
        };
        t(&mut o, "idStanice", &self.id_stanice);
        t(&mut o, "nazovStanice", &self.nazov_stanice);
        o.push(("od".into(), Json::from(self.od)));
        o.push(("do".into(), Json::from(self.do_)));
        o.push(("nazov".into(), Json::from(self.nazov.as_str())));
        if let Some(e) = &self.epizoda {
            let mut eo = Vec::new();
            if let Some(s) = e.seria {
                eo.push(("seria".into(), Json::from(u64::from(s))));
            }
            if let Some(c) = e.cast {
                eo.push(("cast".into(), Json::from(u64::from(c))));
            }
            t(&mut eo, "nazov", &e.nazov);
            o.push(("epizoda".into(), Json::Objekt(eo)));
        }
        t(&mut o, "povodny", &self.povodny);
        if let Some(r) = self.rok {
            o.push(("rok".into(), j_cislo(f64::from(r))));
        }
        if let Some(d) = self.druh {
            o.push(("druh".into(), Json::from(d.id())));
        }
        t(&mut o, "tmdb", &self.tmdb);
        t(&mut o, "imdb", &self.imdb);
        t(&mut o, "epg", &self.epg);
        Json::Objekt(o)
    }
}

/// Prečo sa z označenej relácie nedá urobiť plán.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaOznacenia {
    /// stanica nie je v zozname IPTV (zmenil sa zoznam)
    NeznamaStanica,
    /// stanica nie je zo služby Xtream – archív iných zdrojov zatiaľ nepoznáme
    NieJeXtream,
    /// chyba plánu archívu (bez archívu, bez konca, ešte sa nevysielala, beží, mimo archívu)
    Plan(ChybaPlanu),
}

impl std::fmt::Display for ChybaOznacenia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChybaOznacenia::NeznamaStanica => write!(f, "stanica už nie je v zozname"),
            ChybaOznacenia::NieJeXtream => write!(f, "stanica nemá archív služby Xtream"),
            ChybaOznacenia::Plan(c) => c.fmt(f),
        }
    }
}

impl std::error::Error for ChybaOznacenia {}

/// Označené relácie (množina podľa stanice a začiatku, zoradená podľa začiatku).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Oznacene {
    relacie: Vec<OznacenaRelacia>,
}

impl Oznacene {
    /// Prázdny výber.
    pub fn novy() -> Oznacene {
        Oznacene::default()
    }

    fn pozicia(&self, stanica: &str, od: i64) -> Result<usize, usize> {
        self.relacie.binary_search_by(|x| x.od.cmp(&od).then_with(|| x.stanica.as_str().cmp(stanica)))
    }

    /// Označí reláciu (už označená sa nezmení); vráti `true`, ak pribudla.
    pub fn oznac(&mut self, r: OznacenaRelacia) -> bool {
        match self.pozicia(&r.stanica, r.od) {
            Ok(_) => false,
            Err(i) => {
                self.relacie.insert(i, r);
                true
            }
        }
    }

    /// Označí reláciu programu.
    pub fn oznac_relaciu(&mut self, r: &Relacia, nazov_stanice: Option<&str>) -> bool {
        self.oznac(OznacenaRelacia::z_relacie(r, nazov_stanice))
    }

    /// Zruší označenie; vráti `true`, ak bola označená.
    pub fn odznac(&mut self, stanica: &str, od: i64) -> bool {
        match self.pozicia(stanica, od) {
            Ok(i) => {
                self.relacie.remove(i);
                true
            }
            Err(_) => false,
        }
    }

    /// Prepne označenie relácie (žlté tlačidlo); vráti `true`, ak je teraz označená.
    pub fn prepni(&mut self, r: &Relacia, nazov_stanice: Option<&str>) -> bool {
        !self.odznac(&r.stanica, r.od) && self.oznac_relaciu(r, nazov_stanice)
    }

    /// Je relácia označená?
    pub fn je_oznacena(&self, stanica: &str, od: i64) -> bool {
        self.pozicia(stanica, od).is_ok()
    }

    /// Označené relácie zoradené podľa začiatku.
    pub fn relacie(&self) -> &[OznacenaRelacia] {
        &self.relacie
    }

    pub fn len(&self) -> usize {
        self.relacie.len()
    }

    pub fn is_empty(&self) -> bool {
        self.relacie.is_empty()
    }

    /// Stanice podľa trvalého označenia (H473): označená relácia, ktorej kľúč stanice v novom zozname
    /// poskytovateľa už nie je, dostane kľúč stanice s rovnakým `idStanice` (`nove` = kľúč → trvalé označenie).
    /// Vráti počet presunutých.
    pub fn presun_stanice(&mut self, nove: &[(String, String)]) -> usize {
        let mut n = 0;
        for r in &mut self.relacie {
            if nove.iter().any(|(k, _)| *k == r.stanica) {
                continue;
            }
            if let Some(id) = &r.id_stanice
                && let Some((k, _)) = nove.iter().find(|(_, t)| t == id)
            {
                r.stanica.clone_from(k);
                n += 1;
            }
        }
        if n > 0 {
            self.relacie.sort_by(|a, b| a.od.cmp(&b.od).then_with(|| a.stanica.cmp(&b.stanica)));
            self.relacie.dedup_by(|a, b| a.od == b.od && a.stanica == b.stanica);
        }
        n
    }

    /// Zruší všetky označenia.
    pub fn vycisti(&mut self) {
        self.relacie.clear();
    }

    /// Zápis `vyber-relacii.json` (s poľom `epg` ORCHIDEE).
    pub fn zapis(&self) -> String {
        self.do_json(true).zapis()
    }

    /// **H473:** výber v tvare na odovzdanie inému programu (bez poľa `epg` – presne ako vzor `vyber.json`).
    pub fn do_json(&self, s_epg: bool) -> Json {
        let relacie = self
            .relacie
            .iter()
            .map(|r| {
                let mut j = r.do_json();
                if !s_epg && let Json::Objekt(o) = &mut j {
                    o.retain(|(k, _)| k != "epg");
                }
                j
            })
            .collect();
        Json::Objekt(vec![
            ("format".into(), Json::from(FORMAT_VYBERU)),
            ("verzia".into(), Json::from(VERZIA_VYBERU)),
            ("relacie".into(), Json::Pole(relacie)),
        ])
    }

    /// **H473:** koľko označených relácií ide najviac naraz (prekrývajú sa) – pole `najviacNaraz` Večernice.
    pub fn najviac_naraz(&self) -> usize {
        let mut udalosti: Vec<(i64, i32)> =
            self.relacie.iter().flat_map(|r| [(r.od, 1), (r.do_, -1)]).collect();
        // koniec pred začiatkom v tom istom čase (relácie za sebou sa neprekrývajú)
        udalosti.sort();
        let (mut teraz, mut najviac) = (0i32, 0i32);
        for (_, d) in udalosti {
            teraz += d;
            najviac = najviac.max(teraz);
        }
        najviac as usize
    }

    /// **H473:** doplní trvalé označenie staníc (`idStanice`) tam, kde chýba.
    pub fn dopln_id_stanic(&mut self, id: impl Fn(&str) -> Option<String>) {
        for r in &mut self.relacie {
            if r.id_stanice.is_none() {
                r.id_stanice = id(&r.stanica);
            }
        }
    }

    /// Čítanie `vyber-relacii.json`: chybné záznamy sa vynechajú (vráti ich počet), neznáme polia preskočia,
    /// vyššia verzia sa odmietne.
    pub fn citaj(text: &str) -> Result<(Oznacene, usize), ChybaSuboru> {
        let j = otvor(text, FORMAT_VYBERU, VERZIA_VYBERU)?;
        let mut v = Oznacene::novy();
        let mut chybne = 0;
        for x in j.kluc("relacie").map(Json::prvky).unwrap_or_default() {
            match OznacenaRelacia::z_json(x) {
                Some(r) => {
                    v.oznac(r);
                }
                None => chybne += 1,
            }
        }
        Ok((v, chybne))
    }

    /// Plán sťahovania z archívu pre každú označenú reláciu (v poradí výberu): stanica sa nájde v zozname IPTV podľa
    /// kľúča; plán urobí [`plan_archivu`] so stream_id a dĺžkou archívu stanice.
    pub fn plan(
        &self,
        stanice: &[StanicaIptv],
        prihlasenie: &PrihlasenieXtream,
        teraz: i64,
        volby: &VolbyArchivu,
    ) -> Vec<(&OznacenaRelacia, Result<PlanStiahnutia, ChybaOznacenia>)> {
        self.relacie
            .iter()
            .map(|o| {
                let plan = (|| {
                    let s = stanice
                        .iter()
                        .find(|s| s.kluc.stanica == o.stanica)
                        .ok_or(ChybaOznacenia::NeznamaStanica)?;
                    let stream_id: u64 = s
                        .kluc
                        .stanica
                        .strip_prefix('x')
                        .and_then(|x| x.parse().ok())
                        .ok_or(ChybaOznacenia::NieJeXtream)?;
                    let dni = s.archiv.as_ref().and_then(|a| a.dni).unwrap_or(0);
                    let r = do_relacie_epg(&o.na_relaciu(), s.epg_id.as_deref().unwrap_or(""));
                    plan_archivu(prihlasenie, stream_id, dni, &r, teraz, volby).map_err(ChybaOznacenia::Plan)
                })();
                (o, plan)
            })
            .collect()
    }
}
