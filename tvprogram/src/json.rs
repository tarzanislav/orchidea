//! **Neutrálny JSON** – program staníc pre ľubovoľný iný program (`"format": "program-stanic"`, verzia 1) a zápis
//! filtra. Časy sú celé sekundy od 1970 (UTC); povinné sú `stanica`, `od`, `do` a `nazov`.
//!
//! Pravidlo verzií (dohoda s Večernicou 27. 12. 2026): **nové pole verziu nemení** – čitateľ neznáme polia preskočí;
//! zmena významu alebo zmiznuté pole zvýši verziu o jednu; súbor s **vyššou verziou, než poznáme, sa odmietne**.
//! Chybné záznamy sa vynechajú a spočítajú. Čítač a zapisovač JSON je `orchidea_media::json` (RFC 8259).

use orchidea_media::json::{self, Json};

use crate::filter::{Filter, Priznak};
use crate::model::{Druh, Program, Relacia, Stanica};
use crate::temy::Forma;

/// Formát neutrálneho programu.
pub const FORMAT: &str = "program-stanic";
/// Najvyššia verzia formátu, ktorú poznáme.
pub const VERZIA: u64 = 1;

/// Chyba čítania súboru TV programu (neutrálny JSON, výber relácií, nastavenia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaSuboru {
    /// text nie je platný JSON
    Json(String),
    /// iný formát (pole `format`)
    InyFormat,
    /// súbor je z novšej verzie, než poznáme – odmieta sa
    NovsiaVerzia { verzia: u64, poznane: u64 },
}

impl std::fmt::Display for ChybaSuboru {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChybaSuboru::Json(e) => write!(f, "súbor nie je platný JSON: {e}"),
            ChybaSuboru::InyFormat => write!(f, "súbor má iný formát"),
            ChybaSuboru::NovsiaVerzia { verzia, poznane } => {
                write!(f, "súbor je z novšej verzie ({verzia}), poznáme najviac {poznane}")
            }
        }
    }
}

impl std::error::Error for ChybaSuboru {}

/// Rozloží JSON a overí formát a verziu.
pub fn otvor(text: &str, format: &str, poznane: u64) -> Result<Json, ChybaSuboru> {
    let j = json::rozober(text.as_bytes()).map_err(|e| ChybaSuboru::Json(e.to_string()))?;
    if j.kluc("format").and_then(Json::text).as_deref() != Some(format) {
        return Err(ChybaSuboru::InyFormat);
    }
    let verzia = j.kluc("verzia").and_then(Json::cele).ok_or(ChybaSuboru::InyFormat)?;
    if verzia > poznane {
        return Err(ChybaSuboru::NovsiaVerzia { verzia, poznane });
    }
    Ok(j)
}

/// Neprázdny text.
pub fn text(j: &Json, k: &str) -> Option<String> {
    match j.kluc(k) {
        Some(Json::Text(t)) if !t.is_empty() => Some(t.clone()),
        _ => None,
    }
}

/// Konečné číslo.
pub fn cislo(j: &Json, k: &str) -> Option<f64> {
    match j.kluc(k) {
        Some(c @ Json::Cislo(_)) => c.desatinne(),
        _ => None,
    }
}

/// Zoznam neprázdnych textov.
pub fn texty(j: &Json, k: &str) -> Option<Vec<String>> {
    match j.kluc(k) {
        Some(Json::Pole(p)) => Some(
            p.iter()
                .filter_map(|x| match x {
                    Json::Text(t) if !t.is_empty() => Some(t.clone()),
                    _ => None,
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Číslo do JSON (celé bez desatinnej časti, inak najkratší presný zápis).
pub fn j_cislo(v: f64) -> Json {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Json::Cislo(format!("{}", v as i64))
    } else {
        Json::Cislo(format!("{v}"))
    }
}

/// Zoznam textov do JSON.
pub fn j_texty<S: AsRef<str>>(v: &[S]) -> Json {
    Json::Pole(v.iter().map(|x| Json::Text(x.as_ref().to_string())).collect())
}

/// Stanica z objektu JSON (bez `id` alebo `nazov` → `None`).
pub fn stanica_z_json(x: &Json) -> Option<Stanica> {
    let id = text(x, "id")?;
    let nazov = text(x, "nazov")?;
    let poradie = cislo(x, "poradie").filter(|p| [1.0, 2.0, 3.0, 4.0].contains(p)).map_or(4, |p| p as u8);
    Some(Stanica { id, nazov, krajina: text(x, "krajina"), poradie })
}

/// Relácia z objektu JSON (časy v sekundách); `id` chýba → `stanica-od`. Chybná → `None`.
pub fn relacia_z_json(x: &Json, je_stanica: impl Fn(&str) -> bool) -> Option<Relacia> {
    let stanica = text(x, "stanica").filter(|s| je_stanica(s))?;
    let nazov = text(x, "nazov")?;
    let (od, do_) = (cislo(x, "od")?, cislo(x, "do")?);
    if do_ <= od {
        return None;
    }
    let (od, do_) = (od.round() as i64, do_.round() as i64);
    let druh = text(x, "druh").and_then(|d| Druh::z_id(&d)).unwrap_or(Druh::Zabava);
    let id = text(x, "id").unwrap_or_else(|| format!("{stanica}-{od}"));
    let mut r = Relacia::nova(id, stanica, od, do_, nazov, druh);
    r.zanre = texty(x, "zanre").unwrap_or_default();
    r.povodny = text(x, "povodny");
    r.podnazov = text(x, "podnazov");
    r.opis = text(x, "opis");
    r.tmdb = text(x, "tmdb");
    r.imdb = text(x, "imdb");
    r.rok = cislo(x, "rok").map(|v| v as i32);
    r.hodnotenie = cislo(x, "hodnotenie");
    r.dlzka_filmu = cislo(x, "dlzkaFilmu");
    r.seria = cislo(x, "seria").filter(|v| *v >= 0.0).map(|v| v as u32);
    r.cast = cislo(x, "cast").filter(|v| *v >= 0.0).map(|v| v as u32);
    let ano = |k: &str| matches!(x.kluc(k), Some(Json::Bool(true)));
    r.premiera = ano("premiera");
    r.nazivo = ano("nazivo");
    r.titulky = ano("titulky");
    r.audiokomentar = ano("audiokomentar");
    r.ludia = texty(x, "ludia");
    r.krajiny = texty(x, "krajiny").map(|k| {
        k.into_iter()
            .filter(|k| matches!(k.len(), 2 | 3) && k.bytes().all(|b| b.is_ascii_uppercase()))
            .collect()
    });
    Some(r)
}

/// Výsledok čítania neutrálneho programu.
#[derive(Debug, Clone, PartialEq)]
pub struct NacitanyProgram {
    pub program: Program,
    /// vynechané chybné stanice a relácie
    pub vynechane: usize,
    /// stanice s trvalým označením: `id` v súbore a `idStanice`
    pub trvale: Vec<(String, String)>,
}

/// Prečíta neutrálny JSON programu.
pub fn citaj_json_programu(subor: &str) -> Result<NacitanyProgram, ChybaSuboru> {
    let o = otvor(subor, FORMAT, VERZIA)?;
    let mut vynechane = 0;
    let mut stanice = Vec::new();
    let mut trvale = Vec::new();
    for x in o.kluc("stanice").map(Json::prvky).unwrap_or_default() {
        match stanica_z_json(x) {
            Some(s) => {
                trvale.extend(text(x, "idStanice").map(|t| (s.id.clone(), t)));
                stanice.push(s);
            }
            None => vynechane += 1,
        }
    }
    let mut relacie = Vec::new();
    for x in o.kluc("relacie").map(Json::prvky).unwrap_or_default() {
        match relacia_z_json(x, |s| stanice.iter().any(|st: &Stanica| st.id == s)) {
            Some(r) => relacie.push(r),
            None => vynechane += 1,
        }
    }
    Ok(NacitanyProgram { program: Program { stanice, relacie }, vynechane, trvale })
}

/// Stanica do JSON.
pub fn stanica_do_json(s: &Stanica) -> Json {
    let mut o =
        vec![("id".to_string(), Json::from(s.id.as_str())), ("nazov".into(), Json::from(s.nazov.as_str()))];
    if let Some(k) = &s.krajina {
        o.push(("krajina".into(), Json::from(k.as_str())));
    }
    o.push(("poradie".into(), Json::from(u64::from(s.poradie))));
    Json::Objekt(o)
}

/// Relácia do JSON (časy v sekundách, len zadané polia).
pub fn relacia_do_json(r: &Relacia) -> Json {
    let mut o: Vec<(String, Json)> = vec![
        ("id".into(), Json::from(r.id.as_str())),
        ("stanica".into(), Json::from(r.stanica.as_str())),
        ("od".into(), Json::from(r.od)),
        ("do".into(), Json::from(r.do_)),
        ("nazov".into(), Json::from(r.nazov.as_str())),
        ("druh".into(), Json::from(r.druh.id())),
        ("zanre".into(), j_texty(&r.zanre)),
    ];
    let mut t = |k: &str, v: &Option<String>| {
        if let Some(v) = v {
            o.push((k.into(), Json::from(v.as_str())));
        }
    };
    t("povodny", &r.povodny);
    t("podnazov", &r.podnazov);
    t("opis", &r.opis);
    t("tmdb", &r.tmdb);
    t("imdb", &r.imdb);
    for (k, v) in [
        ("rok", r.rok.map(f64::from)),
        ("hodnotenie", r.hodnotenie),
        ("dlzkaFilmu", r.dlzka_filmu),
        ("seria", r.seria.map(f64::from)),
        ("cast", r.cast.map(f64::from)),
    ] {
        if let Some(v) = v {
            o.push((k.into(), j_cislo(v)));
        }
    }
    for (k, v) in [
        ("premiera", r.premiera),
        ("nazivo", r.nazivo),
        ("titulky", r.titulky),
        ("audiokomentar", r.audiokomentar),
    ] {
        if v {
            o.push((k.into(), Json::Bool(true)));
        }
    }
    if let Some(l) = &r.ludia {
        o.push(("ludia".into(), j_texty(l)));
    }
    if let Some(k) = &r.krajiny {
        o.push(("krajiny".into(), j_texty(k)));
    }
    Json::Objekt(o)
}

/// Neutrálny JSON programu.
pub fn zapis_json_programu(p: &Program) -> String {
    Json::Objekt(vec![
        ("format".into(), Json::from(FORMAT)),
        ("verzia".into(), Json::from(VERZIA)),
        ("stanice".into(), Json::Pole(p.stanice.iter().map(stanica_do_json).collect())),
        ("relacie".into(), Json::Pole(p.relacie.iter().map(relacia_do_json).collect())),
    ])
    .zapis()
}

// ------------------------------------------------------------------------------------------------ filter

fn druhy(j: &Json, k: &str) -> Vec<Druh> {
    texty(j, k).unwrap_or_default().iter().filter_map(|d| Druh::z_id(d)).collect()
}

fn priznaky(j: &Json, k: &str) -> Vec<Priznak> {
    texty(j, k).unwrap_or_default().iter().filter_map(|d| Priznak::z_id(d)).collect()
}

fn cele(j: &Json, k: &str) -> Option<i64> {
    cislo(j, k).map(|v| v as i64)
}

/// Filter z objektu JSON (mená polí ako vo Večernici: `bezDruhov`, `zacatOd` …).
pub fn filter_z_json(j: &Json) -> Filter {
    let cisla = |k: &str| -> Vec<f64> {
        j.kluc(k).map(Json::prvky).unwrap_or_default().iter().filter_map(|x| x.desatinne()).collect()
    };
    Filter {
        druhy: druhy(j, "druhy"),
        bez_druhov: druhy(j, "bezDruhov"),
        zanre: texty(j, "zanre").unwrap_or_default(),
        bez_zanrov: texty(j, "bezZanrov").unwrap_or_default(),
        text: j
            .kluc("text")
            .map(Json::prvky)
            .unwrap_or_default()
            .iter()
            .map(|s| s.prvky().iter().filter_map(|w| w.text()).collect())
            .collect(),
        bez_textu: texty(j, "bezTextu").unwrap_or_default(),
        stanice: texty(j, "stanice").unwrap_or_default(),
        bez_stanic: texty(j, "bezStanic").unwrap_or_default(),
        priznaky: priznaky(j, "priznaky"),
        bez_priznakov: priznaky(j, "bezPriznakov"),
        krajiny: texty(j, "krajiny").unwrap_or_default(),
        forma: match text(j, "forma").as_deref() {
            Some("film") => Some(Forma::Film),
            Some("serial") => Some(Forma::Serial),
            _ => None,
        },
        zacat_od: cele(j, "zacatOd"),
        zacat_do: cele(j, "zacatDo"),
        okna: j
            .kluc("okna")
            .map(Json::prvky)
            .unwrap_or_default()
            .iter()
            .filter_map(|o| {
                let p = o.prvky();
                Some((p.first()?.desatinne()? as i64, p.get(1)?.desatinne()? as i64))
            })
            .collect(),
        skoncit_do: cele(j, "skoncitDo"),
        bezi_v: cele(j, "beziV"),
        bezi_o: cele(j, "beziO"),
        dni: cisla("dni").into_iter().map(|v| v as i64).collect(),
        dni_tyzdna: cisla("dniTyzdna").into_iter().map(|v| v as u32).collect(),
        hodnotenie_od: cislo(j, "hodnotenieOd"),
        dlzka_do: cislo(j, "dlzkaDo"),
        dlzka_od: cislo(j, "dlzkaOd"),
        rok_od: cele(j, "rokOd").map(|v| v as i32),
        rok_do: cele(j, "rokDo").map(|v| v as i32),
    }
}

/// Filter do JSON (len neprázdne polia).
pub fn filter_do_json(f: &Filter) -> Json {
    let mut o: Vec<(String, Json)> = Vec::new();
    let mut zoznam = |k: &str, v: Vec<String>| {
        if !v.is_empty() {
            o.push((k.into(), j_texty(&v)));
        }
    };
    zoznam("druhy", f.druhy.iter().map(|d| d.id().to_string()).collect());
    zoznam("bezDruhov", f.bez_druhov.iter().map(|d| d.id().to_string()).collect());
    zoznam("zanre", f.zanre.clone());
    zoznam("bezZanrov", f.bez_zanrov.clone());
    zoznam("bezTextu", f.bez_textu.clone());
    zoznam("stanice", f.stanice.clone());
    zoznam("bezStanic", f.bez_stanic.clone());
    zoznam("priznaky", f.priznaky.iter().map(|d| d.id().to_string()).collect());
    zoznam("bezPriznakov", f.bez_priznakov.iter().map(|d| d.id().to_string()).collect());
    zoznam("krajiny", f.krajiny.clone());
    if !f.text.is_empty() {
        o.push(("text".into(), Json::Pole(f.text.iter().map(|s| j_texty(s)).collect())));
    }
    if let Some(x) = f.forma {
        o.push(("forma".into(), Json::from(x.id())));
    }
    if !f.okna.is_empty() {
        o.push((
            "okna".into(),
            Json::Pole(f.okna.iter().map(|&(a, b)| Json::Pole(vec![a.into(), b.into()])).collect()),
        ));
    }
    if !f.dni.is_empty() {
        o.push(("dni".into(), Json::Pole(f.dni.iter().map(|&d| d.into()).collect())));
    }
    if !f.dni_tyzdna.is_empty() {
        o.push(("dniTyzdna".into(), Json::Pole(f.dni_tyzdna.iter().map(|&d| u64::from(d).into()).collect())));
    }
    for (k, v) in [
        ("zacatOd", f.zacat_od.map(|v| v as f64)),
        ("zacatDo", f.zacat_do.map(|v| v as f64)),
        ("skoncitDo", f.skoncit_do.map(|v| v as f64)),
        ("beziV", f.bezi_v.map(|v| v as f64)),
        ("beziO", f.bezi_o.map(|v| v as f64)),
        ("hodnotenieOd", f.hodnotenie_od),
        ("dlzkaDo", f.dlzka_do),
        ("dlzkaOd", f.dlzka_od),
        ("rokOd", f.rok_od.map(f64::from)),
        ("rokDo", f.rok_do.map(f64::from)),
    ] {
        if let Some(v) = v {
            o.push((k.into(), j_cislo(v)));
        }
    }
    Json::Objekt(o)
}
