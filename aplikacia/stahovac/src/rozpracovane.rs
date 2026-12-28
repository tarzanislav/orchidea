//! **Rozpracované sťahovania** – `rozpracovane.txt` v priečinku aplikácie: čo sa začalo sťahovať a ešte nie je
//! hotové (prerušené Ctrl+C, výpadkom siete, zatvorením okna). Z riadka sa plán zostaví **znova rovnako** (rovnaký
//! kontrolný súčet hlavičky plánu), takže `lyra_stiahnutie::stiahni` nadviaže na súbor stavu vedľa výstupu.
//!
//! **Bez adries a hesiel:** riadok nesie len identifikátory zo služby (číslo filmu, dielu, stanice), názov, časy
//! relácie a voľby; adresa sa skladá až pri pokračovaní z aktuálneho účtu. Archív si pamätá aj čas, s ktorým sa
//! plán zostavil (okno archívu od neho závisí).

use crate::katalog::{diel, relacia};
use crate::pamat::{riadok_textom, riadok_z_textu};
use lyra_iptv::{FilmXtream, PrihlasenieXtream};
use lyra_stiahnutie::kniznica::DruhTitulu;
use lyra_stiahnutie::{
    ChybaPlanu, PlanStiahnutia, TitulKniznice, VolbyArchivu, plan_archivu, plan_dielu, plan_filmu,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Meno súboru.
pub const SUBOR: &str = "rozpracovane.txt";

/// Z čoho sa plán zostaví.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zdroj {
    Film {
        id: u64,
        meno: String,
        rok: Option<u32>,
        pripona: Option<String>,
    },
    Diel {
        serial: String,
        id: String,
        sezona: u32,
        cislo: Option<u32>,
        meno: String,
        pripona: Option<String>,
    },
    Archiv {
        stream_id: u64,
        archiv_dni: u32,
        zaciatok: i64,
        koniec: i64,
        nazov: String,
        /// čas zostavenia plánu
        teraz: i64,
        predstih_s: i64,
        presah_s: i64,
        posun_servera_min: i32,
        pasmo_mena_min: i32,
    },
}

/// **H476:** ktorým účtom sa sťahovanie začalo – len číslo účtu (0 = účet na pozeranie, inak účet na sťahovanie)
/// a odtlačok bez hesla ([`crate::ucet::Ucet::odtlacok`]); rozpracované pokračuje len tým istým účtom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OznacenieUctu {
    pub id: u32,
    pub odtlacok: u64,
}

impl OznacenieUctu {
    fn do_textu(self) -> String {
        format!("{}:{:016x}", self.id, self.odtlacok)
    }

    fn z_textu(t: &str) -> Option<OznacenieUctu> {
        let (id, o) = t.split_once(':')?;
        Some(OznacenieUctu { id: id.parse().ok()?, odtlacok: u64::from_str_radix(o, 16).ok()? })
    }
}

/// **H476:** podklad na prevod relácie archívu na iný server – meno a `epg_channel_id` stanice z katalógu účtu na
/// pozeranie (trvalé označenie stanice z katalógu Večernice sa z nich zistí pri prevode).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Podklad {
    pub stanica: Option<String>,
    pub epg: Option<String>,
}

/// Jedno rozpracované sťahovanie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rozpracovane {
    pub zdroj: Zdroj,
    pub priecinok: PathBuf,
    /// H476: účet, ktorým sa sťahovanie začalo (`None` = ešte nezačalo)
    pub ucet: Option<OznacenieUctu>,
    /// H476: podklad na prevod na iný server (archív)
    pub podklad: Podklad,
    /// H480: titul do knižnice (druh, séria a diel, rok, TMDB, pôvodný názov – z Večernice alebo plánu)
    pub titul: Option<TitulKniznice>,
}

/// H480: titul v riadku – druh (`film`, `diel`, `relacia`), séria, diel, rok, TMDB, pôvodný názov a `1`, keď sériu
/// zdroj neuviedol.
fn titul_do_textu(t: &Option<TitulKniznice>) -> Vec<String> {
    let Some(t) = t else { return Vec::new() };
    let (druh, seria, diel) = match t.druh {
        DruhTitulu::Film => ("film", None, None),
        DruhTitulu::Diel { seria, diel } => ("diel", Some(seria), diel),
        DruhTitulu::Relacia => ("relacia", None, None),
    };
    let odhad = if t.seria_odhad { "1" } else { "" };
    vec![druh.into(), opt(&seria), opt(&diel), opt(&t.rok), opt(&t.tmdb), opt(&t.povodny), odhad.into()]
}

fn titul_z_textu(r: &[String], i: usize) -> Option<TitulKniznice> {
    let cislo = |k: usize| r.get(i + k).and_then(|t| t.parse::<u64>().ok());
    let druh = match r.get(i)?.as_str() {
        "film" => DruhTitulu::Film,
        "diel" => DruhTitulu::Diel {
            seria: cislo(1).and_then(|n| u32::try_from(n).ok())?,
            diel: cislo(2).and_then(|n| u32::try_from(n).ok()),
        },
        "relacia" => DruhTitulu::Relacia,
        _ => return None,
    };
    Some(TitulKniznice {
        druh,
        seria_odhad: r.get(i + 6).is_some_and(|t| t == "1"),
        rok: cislo(3).and_then(|n| u32::try_from(n).ok()),
        tmdb: cislo(4),
        povodny: r.get(i + 5).filter(|t| !t.is_empty()).cloned(),
        ..TitulKniznice::default()
    })
}

fn opt<T: ToString>(o: &Option<T>) -> String {
    o.as_ref().map_or(String::new(), ToString::to_string)
}

fn cislo<T: std::str::FromStr>(r: &[String], i: usize) -> Option<T> {
    r.get(i)?.parse().ok()
}

fn volitelne<T: std::str::FromStr>(r: &[String], i: usize) -> Option<Option<T>> {
    let v = r.get(i)?;
    if v.is_empty() { Some(None) } else { v.parse().ok().map(Some) }
}

impl Rozpracovane {
    /// Nový záznam (bez účtu a podkladu).
    pub fn novy(zdroj: Zdroj, priecinok: PathBuf) -> Rozpracovane {
        Rozpracovane { zdroj, priecinok, ucet: None, podklad: Podklad::default(), titul: None }
    }

    /// Plán sťahovania z aktuálneho účtu.
    pub fn plan(&self, p: &PrihlasenieXtream) -> Result<PlanStiahnutia, ChybaPlanu> {
        match &self.zdroj {
            Zdroj::Film { id, meno, rok, pripona } => {
                Ok(plan_filmu(p, &film(*id, meno, *rok, pripona.clone())))
            }
            Zdroj::Diel { serial, id, sezona, cislo, meno, pripona } => {
                Ok(plan_dielu(p, serial, &diel(id, *sezona, *cislo, meno, pripona.clone())))
            }
            Zdroj::Archiv {
                stream_id,
                archiv_dni,
                zaciatok,
                koniec,
                nazov,
                teraz,
                predstih_s,
                presah_s,
                posun_servera_min,
                pasmo_mena_min,
            } => {
                let v = VolbyArchivu {
                    predstih_s: *predstih_s,
                    presah_s: *presah_s,
                    posun_servera_min: *posun_servera_min,
                    pasmo_mena_min: *pasmo_mena_min,
                };
                let r = relacia(*zaciatok, Some(*koniec), nazov, true);
                plan_archivu(p, *stream_id, *archiv_dni, &r, *teraz, &v)
            }
        }
    }

    /// Názov na obrazovku.
    pub fn nazov(&self) -> String {
        match &self.zdroj {
            Zdroj::Film { meno, rok, .. } => match rok {
                Some(r) => format!("film: {meno} ({r})"),
                None => format!("film: {meno}"),
            },
            Zdroj::Diel { serial, sezona, cislo, meno, .. } => {
                format!("diel: {serial} S{sezona:02}E{:02} {meno}", cislo.unwrap_or(0))
            }
            Zdroj::Archiv { nazov, .. } => format!("archív: {nazov}"),
        }
    }

    /// Stály kľúč (rovnaký ako `PlanStiahnutia::kluc`).
    pub fn kluc(&self) -> String {
        match &self.zdroj {
            Zdroj::Film { id, .. } => format!("vod:film:{id}"),
            Zdroj::Diel { id, .. } => format!("vod:diel:{id}"),
            Zdroj::Archiv { stream_id, zaciatok, .. } => format!("archiv:{stream_id}:{zaciatok}"),
        }
    }

    fn riadok(&self) -> String {
        let p = self.priecinok.display().to_string();
        let r: Vec<String> = match &self.zdroj {
            Zdroj::Film { id, meno, rok, pripona } => {
                vec!["film".into(), p, id.to_string(), meno.clone(), opt(rok), opt(pripona)]
            }
            Zdroj::Diel { serial, id, sezona, cislo, meno, pripona } => vec![
                "diel".into(),
                p,
                serial.clone(),
                id.clone(),
                sezona.to_string(),
                opt(cislo),
                meno.clone(),
                opt(pripona),
            ],
            Zdroj::Archiv {
                stream_id,
                archiv_dni,
                zaciatok,
                koniec,
                nazov,
                teraz,
                predstih_s,
                presah_s,
                posun_servera_min,
                pasmo_mena_min,
            } => vec![
                "archiv".into(),
                p,
                stream_id.to_string(),
                archiv_dni.to_string(),
                zaciatok.to_string(),
                koniec.to_string(),
                nazov.clone(),
                teraz.to_string(),
                predstih_s.to_string(),
                presah_s.to_string(),
                posun_servera_min.to_string(),
                pasmo_mena_min.to_string(),
            ],
        };
        // H476: účet a podklad na konci (staršie riadky ich nemajú)
        let mut r = r;
        r.push(self.ucet.map(OznacenieUctu::do_textu).unwrap_or_default());
        r.push(opt(&self.podklad.stanica));
        r.push(opt(&self.podklad.epg));
        // H480: titul za podkladom (staršie riadky ho nemajú)
        r.extend(titul_do_textu(&self.titul));
        riadok_textom(&r)
    }

    fn z_riadka(t: &str) -> Option<Rozpracovane> {
        let r = riadok_z_textu(t);
        let priecinok = PathBuf::from(r.get(1)?);
        let zdroj = match r.first()?.as_str() {
            "film" => Zdroj::Film {
                id: cislo(&r, 2)?,
                meno: r.get(3)?.clone(),
                rok: volitelne(&r, 4)?,
                pripona: volitelne(&r, 5)?,
            },
            "diel" => Zdroj::Diel {
                serial: r.get(2)?.clone(),
                id: r.get(3)?.clone(),
                sezona: cislo(&r, 4)?,
                cislo: volitelne(&r, 5)?,
                meno: r.get(6)?.clone(),
                pripona: volitelne(&r, 7)?,
            },
            "archiv" => Zdroj::Archiv {
                stream_id: cislo(&r, 2)?,
                archiv_dni: cislo(&r, 3)?,
                zaciatok: cislo(&r, 4)?,
                koniec: cislo(&r, 5)?,
                nazov: r.get(6)?.clone(),
                teraz: cislo(&r, 7)?,
                predstih_s: cislo(&r, 8)?,
                presah_s: cislo(&r, 9)?,
                posun_servera_min: cislo(&r, 10)?,
                pasmo_mena_min: cislo(&r, 11)?,
            },
            _ => return None,
        };
        let n = match zdroj {
            Zdroj::Film { .. } => 6,
            Zdroj::Diel { .. } => 8,
            Zdroj::Archiv { .. } => 12,
        };
        let text = |i: usize| r.get(i).filter(|t| !t.is_empty()).cloned();
        Some(Rozpracovane {
            zdroj,
            priecinok,
            ucet: r.get(n).and_then(|t| OznacenieUctu::z_textu(t)),
            podklad: Podklad { stanica: text(n + 1), epg: text(n + 2) },
            titul: titul_z_textu(&r, n + 3),
        })
    }
}

/// Film z polí.
pub fn film(id: u64, meno: &str, rok: Option<u32>, pripona: Option<String>) -> FilmXtream {
    FilmXtream {
        id,
        cislo: None,
        meno: meno.to_string(),
        plagat: None,
        kategorie: Vec::new(),
        hodnotenie: None,
        hodnotenie_5: None,
        pridane: None,
        pripona,
        rok,
        tmdb: None,
    }
}

/// Zoznam rozpracovaných.
pub fn nacitaj(priecinok_aplikacie: &Path) -> Vec<Rozpracovane> {
    nacitaj_zo(priecinok_aplikacie, SUBOR)
}

/// **H469:** zoznam v rovnakom tvare z iného súboru (návrh k stiahnutiu `navrh.txt`).
pub fn nacitaj_zo(priecinok_aplikacie: &Path, subor: &str) -> Vec<Rozpracovane> {
    fs::read_to_string(priecinok_aplikacie.join(subor))
        .map(|t| t.lines().filter_map(Rozpracovane::z_riadka).collect())
        .unwrap_or_default()
}

/// Uloží zoznam (dočasný súbor a premenovanie).
pub fn uloz(priecinok_aplikacie: &Path, v: &[Rozpracovane]) -> io::Result<()> {
    uloz_do(priecinok_aplikacie, SUBOR, v)
}

/// **H469:** uloží zoznam do iného súboru (návrh k stiahnutiu) – bez adries a hesiel ako rozpracované.
pub fn uloz_do(priecinok_aplikacie: &Path, subor: &str, v: &[Rozpracovane]) -> io::Result<()> {
    fs::create_dir_all(priecinok_aplikacie)?;
    let mut t = String::new();
    for r in v {
        t.push_str(&r.riadok());
        t.push('\n');
    }
    let c = priecinok_aplikacie.join(subor);
    let d = c.with_extension("txt.novy");
    fs::write(&d, t)?;
    fs::rename(&d, &c)
}

/// Pridá (alebo nahradí rovnaký kľúč).
pub fn pridaj(priecinok_aplikacie: &Path, r: &Rozpracovane) -> io::Result<()> {
    let mut v = nacitaj(priecinok_aplikacie);
    v.retain(|x| x.kluc() != r.kluc());
    v.push(r.clone());
    uloz(priecinok_aplikacie, &v)
}

/// Odoberie podľa kľúča.
pub fn odober(priecinok_aplikacie: &Path, kluc: &str) -> io::Result<()> {
    let mut v = nacitaj(priecinok_aplikacie);
    let pred = v.len();
    v.retain(|x| x.kluc() != kluc);
    if v.len() == pred {
        return Ok(());
    }
    uloz(priecinok_aplikacie, &v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn p() -> PrihlasenieXtream {
        PrihlasenieXtream::nove("http://127.0.0.1:9", "skusobny", "TajneHeslo9")
    }

    #[test]
    fn tam_a_spat_a_rovnaky_plan() {
        let d = std::env::temp_dir().join(format!("orchidea-stahovac-rozp-{}", std::process::id()));
        let v = vec![
            Rozpracovane {
                ucet: Some(OznacenieUctu { id: 2, odtlacok: 0xabc }),
                ..Rozpracovane::novy(
                    Zdroj::Film {
                        id: 501,
                        meno: "Skúšobný\tfilm".into(),
                        rok: Some(2001),
                        pripona: Some("ts".into()),
                    },
                    PathBuf::from("/tmp/a"),
                )
            },
            Rozpracovane::novy(
                Zdroj::Diel {
                    serial: "Seriál".into(),
                    id: "9001".into(),
                    sezona: 1,
                    cislo: None,
                    meno: "Pilot".into(),
                    pripona: None,
                },
                PathBuf::from("/tmp/b"),
            ),
            Rozpracovane {
                ucet: Some(OznacenieUctu { id: 0, odtlacok: u64::MAX }),
                podklad: Podklad { stanica: Some("Javor".into()), epg: Some("javor.sk".into()) },
                zdroj: Zdroj::Archiv {
                    stream_id: 42,
                    archiv_dni: 3,
                    zaciatok: 1_798_200_000,
                    koniec: 1_798_203_600,
                    nazov: "Relácia".into(),
                    teraz: 1_798_300_000,
                    predstih_s: 300,
                    presah_s: 600,
                    posun_servera_min: 60,
                    pasmo_mena_min: 60,
                },
                priecinok: PathBuf::from("/tmp/c"),
                titul: Some(TitulKniznice {
                    druh: DruhTitulu::Diel { seria: 2, diel: Some(7) },
                    rok: Some(2019),
                    tmdb: Some(77),
                    povodny: Some("Lipka a Javor".into()),
                    ..TitulKniznice::default()
                }),
            },
        ];
        uloz(&d, &v).unwrap();
        let n = nacitaj(&d);
        assert_eq!(n, v);
        let text = fs::read_to_string(d.join(SUBOR)).unwrap();
        assert!(!text.contains("TajneHeslo9") && !text.contains("skusobny"), "bez prihlasovacích údajov");
        for r in &n {
            let plan = r.plan(&p()).unwrap();
            assert_eq!(plan.kluc, r.kluc());
            assert_eq!(plan.kontrolny_sucet(), r.plan(&p()).unwrap().kontrolny_sucet());
        }
        // H476: starší riadok (bez účtu a podkladu) sa prečíta
        let stary = Rozpracovane::z_riadka("film\t/tmp/a\t7\tStarý\t\tts").unwrap();
        assert_eq!((stary.ucet, stary.podklad, stary.titul), (None, Podklad::default(), None));
        odober(&d, "vod:diel:9001").unwrap();
        assert_eq!(nacitaj(&d).len(), 2);
        pridaj(&d, &v[0]).unwrap();
        assert_eq!(nacitaj(&d).len(), 2, "rovnaký kľúč sa nahradí");
        let _ = fs::remove_dir_all(&d);
    }
}
