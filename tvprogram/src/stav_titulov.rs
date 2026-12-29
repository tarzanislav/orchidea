//! **Stav titulov** – čo je stiahnuté, rozpozerané, pozreté a čo chce človek vidieť (formát `stav-titulov`,
//! verzia 1; dohodnuté s Večernicou, vlastník schválil 28. 12. 2026). Každý program píše len svoj súbor, cudzie
//! číta a spojí ([`Spojene`]).
//!
//! **Každý stav má vlastný čas zmeny.** Pozreté, rozpozerané a „chcem“ sa spájajú zo všetkých zariadení a platí
//! novšia zmena; zrušenie je tiež zmena (`"ano": false`) a časom sa nemaže. Stiahnuté sa nespája.
//!
//! **Rovnaký titul** sa hľadá zo všetkých súborov naraz, aby nezáležalo na ich poradí:
//! 1. rovnaké `tmdb`,
//! 2. záznamy bez `tmdb` sa spoja podľa `imdb` a skupina sa pridá k titulu s tým istým `imdb`,
//! 3. záznamy bez čísel sa spoja podľa spoločného názvu a roka (rovnaký druh) a skupina sa pridá k titulu s číslom,
//! 4. záznamy bez známeho druhu rovnako, až nakoniec.
//!
//! Skupina sa pridá, len keď sedí **práve jeden** titul. Séria a časť musia byť rovnaké, bez roka sa podľa názvu
//! nespája. V súbore nikdy nie sú cesty, adresy, účty, mená poskytovateľov ani názvy počítačov.

use std::collections::{BTreeSet, HashMap};

use orchidea_media::json::Json;

use crate::filter::kluc_nazvu_a_roka;
use crate::json::{ChybaSuboru, cislo, j_cislo, otvor, text};
use crate::model::{Druh, DruhTitulu, Relacia};

pub const FORMAT: &str = "stav-titulov";
pub const VERZIA: u64 = 1;
/// Najviac titulov v jednom súbore.
pub const NAJVIAC_TITULOV: usize = 5000;
const DEN: i64 = 86_400;
/// Začiatok názvu dávky titulov na výmenu cez web.
pub const DAVKA: &str = "tituly-";
/// Strop dávky (dohoda s Večernicou a Prometeom): zašifrovaná sa zmestí do 128 KiB textu.
pub const DAVKA_TITULOV: usize = 250;
pub const DAVKA_BAJTOV: usize = 92 * 1024;

/// Áno alebo zrušené a kedy sa to zmenilo (1 = čas nepoznáme).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Znacka {
    pub ano: bool,
    pub zmenene: i64,
}

/// Kde človek prestal pozerať (0 = zrušené).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rozpozerane {
    pub podiel: f64,
    pub dlzka: Option<u32>,
    pub zmenene: i64,
}

/// Titul alebo jedna časť seriálu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StavTitulu {
    /// `movie/603` alebo `tv/1396`
    pub tmdb: Option<String>,
    pub imdb: Option<String>,
    /// pôvodný (alebo jediný známy) názov a rok, aj keď je známe číslo
    pub kluc: Option<String>,
    pub druh: Option<DruhTitulu>,
    pub nazov: Option<String>,
    pub povodny: Option<String>,
    pub rok: Option<i32>,
    pub seria: Option<u32>,
    pub cast: Option<u32>,
    pub stiahnute: Option<Znacka>,
    pub rozpozerane: Option<Rozpozerane>,
    pub pozrete: Option<Znacka>,
    pub chcem: Option<Znacka>,
}

type Cast = (Option<u32>, Option<u32>);

fn druh_podla(tmdb: Option<&str>, cast: Option<u32>, druh: Option<DruhTitulu>) -> Option<DruhTitulu> {
    match tmdb {
        Some(t) if t.starts_with("movie/") => Some(DruhTitulu::Film),
        Some(t) if t.starts_with("tv/") => Some(DruhTitulu::Serial),
        _ if cast.is_some() => Some(DruhTitulu::Serial),
        _ => druh,
    }
}

/// `…#1x2` → séria a časť.
fn z_kluca_casti(k: &str) -> Option<Cast> {
    let (s, c) = k.rsplit_once('#')?.1.split_once('x')?;
    Some((s.parse().ok(), Some(c.parse().ok()?)))
}

impl StavTitulu {
    fn cast(&self) -> Cast {
        (self.seria, self.cast)
    }

    /// Názvy s rokom, podľa ktorých sa titul bez čísla hľadá.
    fn nazvy(&self) -> BTreeSet<String> {
        let z_nazvov = [&self.nazov, &self.povodny].into_iter().flatten();
        z_nazvov
            .filter(|_| self.rok.is_some())
            .map(|n| kluc_nazvu_a_roka(n, self.rok))
            .chain(self.kluc.clone())
            .filter(|k| k.split_once('|').is_some_and(|(n, r)| !n.is_empty() && !r.is_empty()))
            .collect()
    }

    /// Doplní `klucTitulu` podľa názvu; bez názvu ostane, čo je.
    pub fn s_klucom(mut self) -> StavTitulu {
        if let Some(n) = self.povodny.as_deref().or(self.nazov.as_deref()) {
            self.kluc = Some(kluc_nazvu_a_roka(n, self.rok));
        }
        self
    }

    fn z_json(x: &Json, teraz: i64) -> Option<StavTitulu> {
        let nezaporne = |k: &str| cislo(x, k).filter(|v| *v >= 0.0).map(|v| v as u32);
        let mut cast = (nezaporne("seria"), nezaporne("cast"));
        if cast.1.is_none() {
            cast = text(x, "klucCasti").and_then(|k| z_kluca_casti(&k)).unwrap_or(cast);
        }
        let tmdb = text(x, "tmdb");
        let druh = match text(x, "druh").as_deref() {
            Some("film") => Some(DruhTitulu::Film),
            Some("serial") => Some(DruhTitulu::Serial),
            _ => None,
        };
        let cas = |s: &Json| {
            s.kluc("zmenene").and_then(Json::cele_so_znamienkom).filter(|z| (0..=teraz + DEN).contains(z))
        };
        let znacka = |k: &str| {
            let s = x.kluc(k)?;
            Some(Znacka { ano: s.kluc("ano")?.logicka()?, zmenene: cas(s)? })
        };
        let rozpozerane = x.kluc("rozpozerane").and_then(|s| {
            Some(Rozpozerane {
                podiel: cislo(s, "podiel").filter(|p| (0.0..=1.0).contains(p))?,
                dlzka: cislo(s, "dlzka").filter(|d| *d > 0.0).map(|d| d as u32),
                zmenene: cas(s)?,
            })
        });
        let t = StavTitulu {
            druh: druh_podla(tmdb.as_deref(), cast.1, druh),
            tmdb,
            imdb: text(x, "imdb"),
            kluc: text(x, "klucTitulu"),
            nazov: text(x, "nazov"),
            povodny: text(x, "povodny"),
            rok: cislo(x, "rok").map(|v| v as i32),
            seria: cast.0,
            cast: cast.1,
            stiahnute: znacka("stiahnute"),
            rozpozerane,
            pozrete: znacka("pozrete"),
            chcem: znacka("chcem"),
        };
        (t.tmdb.is_some() || t.imdb.is_some() || t.kluc.is_some()).then_some(t)
    }

    fn do_json(&self) -> Json {
        let mut o: Vec<(String, Json)> = Vec::new();
        let mut pole = |k: &str, v: Option<Json>| o.extend(v.map(|v| (k.to_string(), v)));
        let t = |v: &Option<String>| v.as_deref().map(Json::from);
        let znacka = |z: Option<Znacka>| {
            z.map(|z| Json::Objekt(vec![("ano".into(), z.ano.into()), ("zmenene".into(), z.zmenene.into())]))
        };
        let druh = self.druh.map(|d| match d {
            DruhTitulu::Film => "film",
            DruhTitulu::Serial => "serial",
        });
        pole("druh", druh.map(Json::from));
        pole("tmdb", t(&self.tmdb));
        pole("imdb", t(&self.imdb));
        pole("klucTitulu", t(&self.kluc));
        let kluc_casti = self.kluc.as_ref().zip(self.cast).map(|(k, c)| {
            let s = self.seria.map(|s| s.to_string()).unwrap_or_default();
            Json::from(format!("{k}#{s}x{c}"))
        });
        pole("klucCasti", kluc_casti);
        pole("nazov", t(&self.nazov));
        pole("povodny", t(&self.povodny));
        pole("rok", self.rok.map(|r| Json::from(i64::from(r))));
        pole("seria", self.seria.map(Json::from));
        pole("cast", self.cast.map(Json::from));
        pole("stiahnute", znacka(self.stiahnute));
        pole(
            "rozpozerane",
            self.rozpozerane.map(|r| {
                let mut v = vec![("podiel".into(), j_cislo((r.podiel * 1000.0).round() / 1000.0))];
                v.extend(r.dlzka.map(|d| ("dlzka".into(), d.into())));
                v.push(("zmenene".into(), r.zmenene.into()));
                Json::Objekt(v)
            }),
        );
        pole("pozrete", znacka(self.pozrete));
        pole("chcem", znacka(self.chcem));
        Json::Objekt(o)
    }

    /// Ten istý titul v **jednom** súbore (číslo, inak názov; tu stačí aj bez roka).
    fn ten_isty(&self, ine: &StavTitulu) -> bool {
        let rovnake = |a: &Option<String>, b: &Option<String>| Some(a.as_ref()? == b.as_ref()?);
        self.cast() == ine.cast()
            && rovnake(&self.tmdb, &ine.tmdb).or_else(|| rovnake(&self.imdb, &ine.imdb)).unwrap_or_else(
                || {
                    (self.druh.is_none() || ine.druh.is_none() || self.druh == ine.druh)
                        && rovnake(&self.kluc, &ine.kluc).unwrap_or(false)
                },
            )
    }

    /// Miesto titulu medzi dávkami (FNV-1a z kľúča a časti, premiešané) – len rozdelenie, nie ochrana.
    fn miesto(&self) -> u64 {
        let kluc = [&self.kluc, &self.tmdb, &self.imdb].into_iter().flatten().next();
        let cast = format!("#{:?}", self.cast());
        let bajty = kluc.map_or("", String::as_str).bytes().chain(cast.bytes());
        let h =
            bajty.fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
        h ^ (h >> 33)
    }

    fn posledna_zmena(&self) -> i64 {
        let z = [self.stiahnute, self.pozrete, self.chcem].into_iter().flatten().map(|z| z.zmenene);
        z.chain(self.rozpozerane.map(|r| r.zmenene)).max().unwrap_or(0)
    }

    fn cele_zrusene(&self) -> bool {
        let z = [self.stiahnute, self.pozrete, self.chcem].into_iter().flatten().any(|z| z.ano);
        !z && self.rozpozerane.is_none_or(|r| r.podiel == 0.0)
    }
}

/// Súbor jedného programu.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Subor {
    /// jeden program na jednom počítači; náhodné, nikdy nie názov počítača
    pub zariadenie: String,
    pub program: Option<String>,
    pub tituly: Vec<StavTitulu>,
}

/// Platné označenie zariadenia: 8 znakov `a-z0-9`.
pub fn platne_zariadenie(z: &str) -> bool {
    z.len() == 8 && z.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

impl Subor {
    pub fn citaj(t: &str, teraz: i64) -> Result<Subor, ChybaSuboru> {
        let j = otvor(t, FORMAT, VERZIA)?;
        let zle = |t: &str| ChybaSuboru::Json(t.into());
        let zariadenie = text(&j, "zariadenie").filter(|z| platne_zariadenie(z));
        let Some(Json::Pole(p)) = j.kluc("tituly") else { return Err(zle("chýbajú tituly")) };
        Ok(Subor {
            zariadenie: zariadenie.ok_or_else(|| zle("chýba označenie zariadenia"))?,
            program: text(&j, "program"),
            tituly: p.iter().take(NAJVIAC_TITULOV).filter_map(|x| StavTitulu::z_json(x, teraz)).collect(),
        })
    }

    pub fn zapis(&self, kedy: i64) -> String {
        let mut o = vec![
            ("format".to_string(), Json::from(FORMAT)),
            ("verzia".into(), VERZIA.into()),
            ("kedy".into(), kedy.into()),
        ];
        o.extend(self.program.as_deref().map(|p| ("program".into(), p.into())));
        o.push(("zariadenie".into(), self.zariadenie.as_str().into()));
        o.push(("tituly".into(), Json::Pole(self.tituly.iter().map(StavTitulu::do_json).collect())));
        Json::Objekt(o).zapis()
    }

    /// Rozdelí tituly do dávok na výmenu cez web: názov dávky a jej obsah, najviac [`DAVKA_TITULOV`] titulov
    /// a [`DAVKA_BAJTOV`]. Titul patrí do dávky podľa odtlačku svojho kľúča, preto zmena titulu zmení len jednu
    /// dávku a preplnená sa rozdelí na dve. `doterajsie` sú názvy dávok, ktoré už existujú; naspäť sa nespájajú, aby
    /// sa pri strope nedelili a nespájali dookola. Bez zmeny titulov je obsah do bajtu rovnaký.
    pub fn davky(&self, doterajsie: &[&str]) -> Vec<(String, String)> {
        let mut hotove = Vec::new();
        let vsetky: Vec<(u64, &StavTitulu)> = self.tituly.iter().map(|t| (t.miesto(), t)).collect();
        self.rozdel(vsetky, String::new(), doterajsie, &mut hotove);
        hotove
    }

    fn rozdel(
        &self,
        tituly: Vec<(u64, &StavTitulu)>,
        cesta: String,
        doterajsie: &[&str],
        von: &mut Vec<(String, String)>,
    ) {
        if tituly.is_empty() {
            return;
        }
        let nazov = format!("{DAVKA}{cesta}");
        let hlbsie = doterajsie.iter().any(|d| d.len() > nazov.len() && d.starts_with(&nazov));
        if !hlbsie && tituly.len() <= DAVKA_TITULOV || cesta.len() == 63 {
            let davka = Subor {
                zariadenie: self.zariadenie.clone(),
                program: self.program.clone(),
                tituly: tituly.iter().map(|t| t.1.clone()).collect(),
            };
            let kedy = davka.tituly.iter().map(StavTitulu::posledna_zmena).max().unwrap_or(0);
            let obsah = davka.zapis(kedy);
            if obsah.len() <= DAVKA_BAJTOV {
                von.push((nazov, obsah));
                return;
            }
        }
        if cesta.len() == 63 {
            return;
        }
        let bit = 1u64 << (63 - cesta.len());
        let (nuly, jednotky): (Vec<_>, Vec<_>) = tituly.into_iter().partition(|t| t.0 & bit == 0);
        self.rozdel(nuly, format!("{cesta}0"), doterajsie, von);
        self.rozdel(jednotky, format!("{cesta}1"), doterajsie, von);
    }

    /// Záznam titulu v tomto súbore; keď chýba, vznikne. Doplní údaje, ktoré doteraz neboli známe.
    fn zaznam(&mut self, t: &StavTitulu) -> &mut StavTitulu {
        let t = &t.clone().s_klucom();
        let i = self.tituly.iter().position(|x| x.ten_isty(t)).unwrap_or_else(|| {
            self.tituly.push(StavTitulu {
                stiahnute: None,
                rozpozerane: None,
                pozrete: None,
                chcem: None,
                ..t.clone()
            });
            self.tituly.len() - 1
        });
        let x = &mut self.tituly[i];
        x.tmdb = x.tmdb.take().or_else(|| t.tmdb.clone());
        x.imdb = x.imdb.take().or_else(|| t.imdb.clone());
        x.nazov = x.nazov.take().or_else(|| t.nazov.clone());
        x.povodny = x.povodny.take().or_else(|| t.povodny.clone());
        x.rok = x.rok.or(t.rok);
        x.druh = x.druh.or(t.druh);
        *x = std::mem::take(x).s_klucom();
        x
    }

    /// Titul je na tomto zariadení stiahnutý; `true` = zmena.
    pub fn stiahnute(&mut self, t: &StavTitulu, teraz: i64) -> bool {
        let x = self.zaznam(t);
        if x.stiahnute.is_some_and(|z| z.ano) {
            return false;
        }
        let predtym = x.stiahnute.map_or(0, |z| z.zmenene);
        x.stiahnute = Some(Znacka { ano: true, zmenene: teraz.max(predtym + 1) });
        self.orez();
        true
    }

    /// Označenie od človeka.
    pub fn oznac(&mut self, t: &StavTitulu, co: Oznacenie, z: Znacka) {
        let x = self.zaznam(t);
        match co {
            Oznacenie::Pozrete => x.pozrete = Some(z),
            Oznacenie::Chcem => x.chcem = Some(z),
        }
        self.orez();
    }

    /// Kde človek pri pozeraní skončil.
    pub fn rozpozeraj(&mut self, t: &StavTitulu, r: Rozpozerane) {
        self.zaznam(t).rozpozerane = Some(r);
        self.orez();
    }

    /// Prevezme pozreté, rozpozerané a „chcem“ zo súboru, ktorý zmizol. Nie je to nová zmena, časy ostanú.
    pub fn prevezmi(&mut self, zaniknuty: &Subor) {
        for t in &zaniknuty.tituly {
            if t.pozrete.is_none() && t.chcem.is_none() && t.rozpozerane.is_none() {
                continue;
            }
            let x = self.zaznam(t);
            let novsia = |a: Option<Znacka>, b: Option<Znacka>| match (a, b) {
                (Some(a), Some(b)) if b.zmenene <= a.zmenene => Some(a),
                (a, b) => b.or(a),
            };
            x.pozrete = novsia(x.pozrete, t.pozrete);
            x.chcem = novsia(x.chcem, t.chcem);
            if t.rozpozerane.is_some_and(|n| x.rozpozerane.is_none_or(|r| n.zmenene > r.zmenene)) {
                x.rozpozerane = t.rozpozerane;
            }
        }
        self.orez();
    }

    /// Pri strope odídu najprv najstaršie zrušené, potom najstaršie.
    fn orez(&mut self) {
        while self.tituly.len() > NAJVIAC_TITULOV {
            let i = (0..self.tituly.len())
                .min_by_key(|&i| (!self.tituly[i].cele_zrusene(), self.tituly[i].posledna_zmena()));
            self.tituly.remove(i.unwrap_or(0));
        }
    }
}

/// Čo človek označuje.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oznacenie {
    Pozrete,
    Chcem,
}

/// Titul spojený zo všetkých súborov.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Titul {
    pub tmdb: Option<String>,
    pub druh: Option<DruhTitulu>,
    pub nazov: Option<String>,
    pub rozpozerane: Option<Rozpozerane>,
    pub pozrete: Option<Znacka>,
    pub chcem: Option<Znacka>,
    /// zariadenia, na ktorých je stiahnutý
    pub stiahnute: Vec<String>,
}

/// Stav relácie v TV programe.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StavVPrograme {
    /// na tomto počítači (ORCHIDEA alebo Večernica)
    pub stiahnute: bool,
    /// len na inom počítači (prišlo cez web)
    pub stiahnute_inde: bool,
    pub pozrete: bool,
    pub chcem: bool,
    pub rozpozerane: Option<f64>,
}

impl StavVPrograme {
    pub fn prazdny(&self) -> bool {
        *self == StavVPrograme::default()
    }
}

/// Záznam a zariadenie, z ktorého je.
type Zaznam<'a> = (&'a StavTitulu, &'a str);

/// Rozdelí záznamy na skupiny prepojené spoločným kľúčom.
fn prepojene<K: std::hash::Hash + Eq>(zaznamy: &[usize], kluce: impl Fn(usize) -> Vec<K>) -> Vec<Vec<usize>> {
    fn koren(rodic: &mut [usize], mut i: usize) -> usize {
        while rodic[i] != i {
            rodic[i] = rodic[rodic[i]];
            i = rodic[i];
        }
        i
    }
    let mut rodic: Vec<usize> = (0..zaznamy.len()).collect();
    let mut prvy: HashMap<K, usize> = HashMap::new();
    for (i, z) in zaznamy.iter().enumerate() {
        for k in kluce(*z) {
            let j = *prvy.entry(k).or_insert(i);
            let (a, b) = (koren(&mut rodic, i), koren(&mut rodic, j));
            rodic[a.max(b)] = a.min(b);
        }
    }
    let mut v: Vec<Vec<usize>> = Vec::new();
    let mut kde: HashMap<usize, usize> = HashMap::new();
    for (i, z) in zaznamy.iter().enumerate() {
        let k = *kde.entry(koren(&mut rodic, i)).or_insert_with(|| {
            v.push(Vec::new());
            v.len() - 1
        });
        v[k].push(*z);
    }
    v
}

/// Všetky súbory spolu, s vyhľadávaním podľa relácie.
#[derive(Debug, Clone, Default)]
pub struct Spojene {
    tituly: Vec<Titul>,
    tmdb: HashMap<(String, Cast), usize>,
    imdb: HashMap<(String, Cast), Vec<usize>>,
    nazvy: HashMap<(String, Cast), Vec<usize>>,
    /// zariadenia na iných počítačoch
    inde: BTreeSet<String>,
}

impl Spojene {
    /// Súbory z tohto počítača a stavy, ktoré prišli cez web.
    pub fn s_webom(subory: &[&Subor], web: &[Subor]) -> Spojene {
        let vsetky: Vec<&Subor> = subory.iter().copied().chain(web).collect();
        let tu = |z: &str| subory.iter().any(|s| s.zariadenie == z);
        let inde = web.iter().filter(|s| !tu(&s.zariadenie)).map(|s| s.zariadenie.clone()).collect();
        Spojene { inde, ..Spojene::zo_suborov(&vsetky) }
    }

    pub fn zo_suborov(subory: &[&Subor]) -> Spojene {
        let z: Vec<Zaznam> =
            subory.iter().flat_map(|s| s.tituly.iter().map(|t| (t, s.zariadenie.as_str()))).collect();
        let ktore =
            |f: &dyn Fn(&StavTitulu) -> bool| -> Vec<usize> { (0..z.len()).filter(|i| f(z[*i].0)).collect() };
        let bez_cisla = |t: &StavTitulu| t.tmdb.is_none() && t.imdb.is_none();
        let mut skupiny = prepojene(&ktore(&|t| t.tmdb.is_some()), |i| vec![(&z[i].0.tmdb, z[i].0.cast())]);
        let podla_imdb = prepojene(&ktore(&|t| t.tmdb.is_none() && t.imdb.is_some()), |i| {
            vec![(&z[i].0.imdb, z[i].0.cast())]
        });
        pridaj(&mut skupiny, podla_imdb, |i| {
            z[i].0.imdb.iter().map(|x| (x.clone(), z[i].0.cast())).collect()
        });
        let nazvy = |i: usize| -> Vec<(String, Cast)> {
            z[i].0.nazvy().into_iter().map(|n| (n, z[i].0.cast())).collect()
        };
        // so známym druhom: názov patrí k druhu; skupina bez druhu (len imdb) sedí ku každému
        let s_druhom = prepojene(&ktore(&|t| bez_cisla(t) && t.druh.is_some()), |i| {
            nazvy(i).into_iter().map(|n| (n, z[i].0.druh)).collect()
        });
        pridaj_podla(&mut skupiny, s_druhom, nazvy, |nova, skupina| {
            let druhy = |s: &[usize]| s.iter().filter_map(|i| z[*i].0.druh).collect::<Vec<_>>();
            let (n, s) = (druhy(nova), druhy(skupina));
            s.is_empty() || n.iter().all(|d| s.contains(d))
        });
        let bez_druhu = prepojene(&ktore(&|t| bez_cisla(t) && t.druh.is_none()), nazvy);
        pridaj(&mut skupiny, bez_druhu, nazvy);

        let mut v = Spojene::default();
        for s in skupiny {
            let i = v.tituly.len();
            for &k in &s {
                let (t, cast) = (z[k].0, z[k].0.cast());
                let pridaj = |m: &mut HashMap<(String, Cast), Vec<usize>>, x: &str| {
                    let e = m.entry((x.to_string(), cast)).or_default();
                    if e.last() != Some(&i) {
                        e.push(i);
                    }
                };
                if let Some(x) = &t.imdb {
                    pridaj(&mut v.imdb, x);
                }
                for n in t.nazvy() {
                    pridaj(&mut v.nazvy, &n);
                }
                if let Some(x) = &t.tmdb {
                    v.tmdb.insert((x.clone(), cast), i);
                }
            }
            v.tituly.push(spoj(&s.iter().map(|&k| z[k]).collect::<Vec<_>>()));
        }
        v
    }

    pub fn tituly(&self) -> &[Titul] {
        &self.tituly
    }

    fn najdi(&self, r: &Relacia, cast: Cast) -> Option<&Titul> {
        let jediny = |v: Option<&Vec<usize>>| v.and_then(|v| (v.len() == 1).then(|| &self.tituly[v[0]]));
        if let Some(t) = r.tmdb.as_ref().and_then(|t| self.tmdb.get(&(t.clone(), cast))) {
            return Some(&self.tituly[*t]);
        }
        if let Some(t) = r.imdb.as_ref().and_then(|t| jediny(self.imdb.get(&(t.clone(), cast)))) {
            return Some(t);
        }
        r.rok?;
        let druh = match r.druh {
            _ if r.cast.is_some() => Some(DruhTitulu::Serial),
            Druh::Film => Some(DruhTitulu::Film),
            Druh::Serial => Some(DruhTitulu::Serial),
            _ => None,
        };
        let kandidati: BTreeSet<usize> = [Some(&r.nazov), r.povodny.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(|n| self.nazvy.get(&(kluc_nazvu_a_roka(n, r.rok), cast)))
            .flatten()
            .copied()
            .filter(|i| {
                let t = &self.tituly[*i];
                // dve rôzne čísla nie sú ten istý titul
                (t.druh.is_none() || druh.is_none() || t.druh == druh)
                    && (r.tmdb.is_none() || t.tmdb.is_none())
            })
            .collect();
        (kandidati.len() == 1).then(|| &self.tituly[*kandidati.first().expect("jeden kandidát")])
    }

    /// Kedy sa označenie tejto relácie (pri časti len tejto časti) naposledy zmenilo.
    pub fn zmenene(&self, r: &Relacia, co: Oznacenie) -> Option<i64> {
        let t = self.najdi(r, if r.cast.is_some() { (r.seria, r.cast) } else { (None, None) })?;
        let z = match co {
            Oznacenie::Pozrete => t.pozrete,
            Oznacenie::Chcem => t.chcem,
        };
        z.map(|z| z.zmenene)
    }

    /// Kde sa pri tejto relácii (pri časti len tejto časti) naposledy skončilo, aj keď je medzitým pozretá.
    pub fn rozpozerane(&self, r: &Relacia) -> Option<Rozpozerane> {
        self.najdi(r, if r.cast.is_some() { (r.seria, r.cast) } else { (None, None) })?.rozpozerane
    }

    /// Čo o relácii vieme. Celý seriál platí aj pre jeho časti, stiahnuté a rozpozerané len pre tú istú časť.
    pub fn stav(&self, r: &Relacia) -> StavVPrograme {
        if self.tituly.is_empty() {
            return StavVPrograme::default();
        }
        let cely = self.najdi(r, (None, None));
        let presne = if r.cast.is_some() { self.najdi(r, (r.seria, r.cast)) } else { cely };
        let ano = |f: fn(&Titul) -> Option<Znacka>| {
            presne.and_then(f).or_else(|| cely.and_then(f)).filter(|z| z.ano)
        };
        let pozrete = ano(|t| t.pozrete);
        let rozpozerane = presne
            .and_then(|t| t.rozpozerane)
            .filter(|r| r.podiel > 0.0 && pozrete.is_none_or(|p| r.zmenene > p.zmenene));
        let kde = presne.map(|t| t.stiahnute.as_slice()).unwrap_or_default();
        let stiahnute = kde.iter().any(|z| !self.inde.contains(z));
        StavVPrograme {
            stiahnute,
            stiahnute_inde: !stiahnute && !kde.is_empty(),
            pozrete: pozrete.is_some(),
            chcem: ano(|t| t.chcem).is_some(),
            rozpozerane: rozpozerane.map(|r| r.podiel),
        }
    }
}

fn pridaj(
    skupiny: &mut Vec<Vec<usize>>,
    dalsie: Vec<Vec<usize>>,
    kluce: impl Fn(usize) -> Vec<(String, Cast)>,
) {
    pridaj_podla(skupiny, dalsie, kluce, |_, _| true);
}

/// Nové skupiny pridá k doterajším so spoločným kľúčom, keď sedí práve jedna; inak ostanú samostatné. Všetko sa
/// porovnáva s doterajším stavom, výsledok preto nezávisí od poradia.
fn pridaj_podla(
    skupiny: &mut Vec<Vec<usize>>,
    dalsie: Vec<Vec<usize>>,
    kluce: impl Fn(usize) -> Vec<(String, Cast)>,
    sedi: impl Fn(&[usize], &[usize]) -> bool,
) {
    let mut kde: HashMap<(String, Cast), BTreeSet<usize>> = HashMap::new();
    for (i, s) in skupiny.iter().enumerate() {
        for k in s.iter().flat_map(|z| kluce(*z)) {
            kde.entry(k).or_default().insert(i);
        }
    }
    let ciele: Vec<Option<usize>> = dalsie
        .iter()
        .map(|d| {
            let v: BTreeSet<usize> = d
                .iter()
                .flat_map(|z| kluce(*z))
                .filter_map(|k| kde.get(&k))
                .flatten()
                .copied()
                .filter(|i| sedi(d, &skupiny[*i]))
                .collect();
            (v.len() == 1).then(|| v.first().copied()).flatten()
        })
        .collect();
    for (d, c) in dalsie.into_iter().zip(ciele) {
        match c {
            Some(i) => skupiny[i].extend(d),
            None => skupiny.push(d),
        }
    }
}

/// Jeden titul zo všetkých jeho záznamov.
fn spoj(v: &[Zaznam]) -> Titul {
    let znacka = |f: fn(&StavTitulu) -> Option<Znacka>| {
        v.iter()
            .filter_map(|(t, z)| Some((f(t)?, *z)))
            .max_by_key(|(s, z)| (s.zmenene, *z, s.ano))
            .map(|x| x.0)
    };
    let text = |f: fn(&StavTitulu) -> &Option<String>| {
        v.iter().filter_map(|(t, z)| Some((*z, f(t).clone()?))).min().map(|x| x.1)
    };
    let stiahnute: BTreeSet<&str> =
        v.iter().filter(|(t, _)| t.stiahnute.is_some_and(|z| z.ano)).map(|x| x.1).collect();
    Titul {
        tmdb: text(|t| &t.tmdb),
        druh: v.iter().filter_map(|(t, _)| t.druh).min_by_key(|d| *d == DruhTitulu::Serial),
        nazov: text(|t| &t.nazov),
        rozpozerane: v
            .iter()
            .filter_map(|(t, z)| Some((t.rozpozerane?, *z)))
            .max_by(|(a, x), (b, y)| {
                (a.zmenene, *x).cmp(&(b.zmenene, *y)).then(a.podiel.total_cmp(&b.podiel))
            })
            .map(|x| x.0),
        pozrete: znacka(|t| t.pozrete),
        chcem: znacka(|t| t.chcem),
        stiahnute: stiahnute.into_iter().map(str::to_string).collect(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Dávky na web: držia stropy, spolu dajú všetky tituly a zmena jedného titulu sa dotkne len jednej.
    #[test]
    fn davky_na_web() {
        let mut s =
            Subor { zariadenie: "abcd1234".into(), program: Some("orchidea".into()), ..Subor::default() };
        let titul = |i: usize| StavTitulu {
            druh: Some(DruhTitulu::Film),
            nazov: Some(format!("Vymyslený film s dlhším názvom číslo {i}")),
            rok: Some(1950 + (i % 70) as i32),
            ..StavTitulu::default()
        };
        assert!(s.davky(&[]).is_empty());
        for i in 0..249 {
            s.stiahnute(&titul(i), 1000 + i as i64);
        }
        let jedna = s.davky(&[]);
        assert_eq!((jedna.len(), jedna[0].0.as_str()), (1, DAVKA));
        assert_eq!(s.davky(&[DAVKA]), jedna, "bez zmeny do bajtu rovnaké");
        for i in 249..3000 {
            s.stiahnute(&titul(i), 1000 + i as i64);
        }
        let v = s.davky(&[DAVKA]);
        let mena: Vec<&str> = v.iter().map(|d| d.0.as_str()).collect();
        let precitane: Vec<Subor> = v.iter().map(|d| Subor::citaj(&d.1, 9000).unwrap()).collect();
        assert!(precitane.iter().all(|d| d.tituly.len() <= DAVKA_TITULOV && d.zariadenie == s.zariadenie));
        assert!(v.iter().all(|d| d.1.len() <= DAVKA_BAJTOV));
        assert_eq!(precitane.iter().map(|d| d.tituly.len()).sum::<usize>(), 3000);

        // zmena jedného titulu
        let z = Subor {
            tituly: vec![StavTitulu {
                pozrete: Some(Znacka { ano: true, zmenene: 8000 }),
                ..titul(7).s_klucom()
            }],
            ..s.clone()
        };
        let mut po = s.clone();
        po.prevezmi(&z);
        let w = po.davky(&mena);
        assert_eq!(w.len(), v.len());
        assert_eq!(w.iter().zip(&v).filter(|(a, b)| a != b).count(), 1);
        // po ubudnutí titulov sa dávky nespoja naspäť
        po.tituly.truncate(100);
        assert!(po.davky(&mena).iter().all(|d| mena.contains(&d.0.as_str())));
        assert_eq!(po.davky(&[]).len(), 1);
        // všetky stavy a dlhé názvy: rozhoduje veľkosť, nie počet
        let mut velky = s.clone();
        velky.tituly.truncate(249);
        for t in &mut velky.tituly {
            t.povodny = Some("Ž".repeat(200));
        }
        let v = velky.davky(&[]);
        assert!(v.len() > 1 && v.iter().all(|d| d.1.len() <= DAVKA_BAJTOV));
    }

    const TERAZ: i64 = 1_798_480_800;

    fn citaj(t: &str) -> Subor {
        Subor::citaj(t, TERAZ).unwrap()
    }

    fn popis(v: &Spojene) -> Vec<String> {
        let mut p: Vec<String> = v.tituly().iter().map(|t| format!("{t:?}")).collect();
        p.sort();
        p
    }

    fn titul<'a>(v: &'a Spojene, nazov: &str) -> &'a Titul {
        v.tituly().iter().find(|t| t.nazov.as_deref() == Some(nazov)).unwrap()
    }

    #[test]
    fn spolocne_vzory() {
        let a = citaj(include_str!("../tests/vymena/stav-titulov-uplny.json"));
        let b = citaj(include_str!("../tests/vymena/stav-titulov-chybajuce-polia.json"));
        assert_eq!((a.tituly.len(), b.tituly.len()), (4, 4));
        // tretí záznam: platí len pozreté; stiahnuté nemá čas, podiel je mimo rozsahu, druh neznámy
        let t = &b.tituly[1];
        assert_eq!((t.stiahnute, t.rozpozerane, t.druh), (None, None, Some(DruhTitulu::Film)));
        for poradie in [[&a, &b], [&b, &a]] {
            let v = Spojene::zo_suborov(&poradie);
            assert_eq!(v.tituly().len(), 5);
            let med = titul(&v, "Lipový med");
            assert_eq!(med.pozrete, Some(Znacka { ano: true, zmenene: 1_798_480_740 }));
            assert_eq!(med.stiahnute, ["k7m2q9xd"]);
            let zahrada = titul(&v, "Modrá záhrada");
            assert_eq!(zahrada.pozrete, Some(Znacka { ano: false, zmenene: 1_798_480_400 }));
            assert!(titul(&v, "Strážca majáka").chcem.unwrap().ano);
            assert_eq!(titul(&v, "Tichý prístav").rozpozerane.unwrap().podiel, 0.5);
        }
        assert!(matches!(
            Subor::citaj(include_str!("../tests/vymena/stav-titulov-vyssia-verzia.json"), TERAZ),
            Err(ChybaSuboru::NovsiaVerzia { verzia: 2, poznane: 1 })
        ));
        // čo prečítame, to rovnaké zapíšeme
        assert_eq!(citaj(&a.zapis(TERAZ)), a);
    }

    #[test]
    fn dva_nazvy_toho_isteho_filmu() {
        let s = [
            citaj(include_str!("../tests/vymena/stav-titulov-dva-nazvy-a.json")),
            citaj(include_str!("../tests/vymena/stav-titulov-dva-nazvy-b.json")),
            citaj(include_str!("../tests/vymena/stav-titulov-dva-nazvy-c.json")),
        ];
        for p in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let v = Spojene::zo_suborov(&p.map(|i| &s[i]));
            assert_eq!(v.tituly().len(), 2, "{p:?}");
            let f = v.tituly().iter().find(|t| t.druh == Some(DruhTitulu::Film)).unwrap();
            assert!(f.chcem.unwrap().ano);
            assert_eq!(f.pozrete, Some(Znacka { ano: false, zmenene: 1_798_479_800 }));
        }
    }

    /// Náhodné záznamy s malým počtom názvov a čísel (veľa stretov): výsledok nesmie závisieť od poradia.
    #[test]
    fn poradie_zaznamov_nic_nemeni() {
        let mut stav = 7u64;
        let mut n = |m: u64| {
            stav = stav.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (stav >> 33) % m
        };
        for _ in 0..1500 {
            let mut z: Vec<(usize, StavTitulu)> = (0..3 + n(7))
                .map(|_| {
                    let serial = n(3) == 0;
                    let cislo = |k: u64, a: &str| (k < 2).then(|| format!("{a}{k}"));
                    let mut t = StavTitulu {
                        tmdb: cislo(n(5), if serial { "tv/" } else { "movie/" }),
                        imdb: cislo(n(5), "tt"),
                        nazov: Some(["Aa", "Bb", "Cc"][n(3) as usize].into()),
                        povodny: [None, Some("Aa"), Some("Bb"), Some("Dd")][n(4) as usize].map(String::from),
                        rok: [None, Some(2000), Some(2001)][n(3) as usize],
                        ..StavTitulu::default()
                    };
                    if serial && n(2) == 0 {
                        (t.seria, t.cast) = (Some(1), Some(1));
                    }
                    let d = [None, Some(DruhTitulu::Film), Some(DruhTitulu::Serial)][n(3) as usize];
                    t.druh = druh_podla(t.tmdb.as_deref(), t.cast, d);
                    t.pozrete = Some(Znacka { ano: n(2) == 0, zmenene: n(4) as i64 });
                    t.chcem = (n(2) == 0).then(|| Znacka { ano: n(2) == 0, zmenene: n(4) as i64 });
                    (n(3) as usize, t.s_klucom())
                })
                .collect();
            let spoj = |z: &[(usize, StavTitulu)]| {
                let s = ["a", "b", "c"].map(|m| Subor { zariadenie: m.into(), ..Subor::default() });
                let mut s = s.to_vec();
                for (k, t) in z {
                    s[*k].tituly.push(t.clone());
                }
                popis(&Spojene::zo_suborov(&s.iter().collect::<Vec<_>>()))
            };
            let prvy = spoj(&z);
            for _ in 0..4 {
                for i in (1..z.len()).rev() {
                    z.swap(i, n(i as u64 + 1) as usize);
                }
                assert_eq!(spoj(&z), prvy);
            }
        }
    }

    #[test]
    fn zrusenie_prezije_inu_zmenu_na_druhom_zariadeni() {
        let t = StavTitulu { nazov: Some("Lipový med".into()), rok: Some(2012), ..StavTitulu::default() };
        let mut a = Subor { zariadenie: "aaaaaaaa".into(), ..Subor::default() };
        a.zaznam(&t).pozrete = Some(Znacka { ano: false, zmenene: 100 });
        let mut b = Subor { zariadenie: "bbbbbbbb".into(), ..Subor::default() };
        b.zaznam(&t).pozrete = Some(Znacka { ano: true, zmenene: 10 });
        assert!(b.stiahnute(&t, 200) && !b.stiahnute(&t, 300));
        let v = Spojene::zo_suborov(&[&a, &b]);
        assert_eq!(v.tituly().len(), 1);
        assert!(!v.tituly()[0].pozrete.unwrap().ano);
        assert_eq!(v.tituly()[0].stiahnute, ["bbbbbbbb"]);
        // súbor B zmizol: A prevezme jeho stavy s pôvodným časom, stiahnuté nie
        a.prevezmi(&b);
        assert_eq!(a.tituly.len(), 1);
        assert_eq!(a.tituly[0].pozrete, Some(Znacka { ano: false, zmenene: 100 }));
        assert_eq!(a.tituly[0].stiahnute, None);
        b.prevezmi(&a);
        assert_eq!(b.tituly[0].pozrete, Some(Znacka { ano: false, zmenene: 100 }));
    }

    #[test]
    fn stav_relacie_v_programe() {
        let v = Spojene::zo_suborov(&[&citaj(include_str!("../tests/vymena/stav-titulov-uplny.json"))]);
        let r = |nazov: &str, rok, druh| {
            let mut r = Relacia::nova("1", "a", 0, 60, nazov, druh);
            r.rok = rok;
            r
        };
        let s = v.stav(&r("Lipový med", Some(2012), Druh::Film));
        assert!(s.pozrete && s.stiahnute && !s.chcem);
        assert!(v.stav(&r("Lipový med", None, Druh::Film)).prazdny(), "bez roka sa podľa názvu nehľadá");
        assert!(v.stav(&r("Lipový med", Some(2012), Druh::Serial)).prazdny(), "iný druh");
        let s = v.stav(&r("STRÁŽCA MAJÁKA", Some(1987), Druh::Film));
        assert_eq!((s.chcem, s.rozpozerane), (true, Some(0.42)));
        // zrušené sa neukáže
        assert!(v.stav(&r("Modrá záhrada", Some(2005), Druh::Film)).prazdny());
        // časť seriálu podľa čísla; iná časť nie
        let mut c = r("Iný názov", None, Druh::Serial);
        (c.tmdb, c.seria, c.cast) = (Some("tv/990000002".into()), Some(1), Some(2));
        assert!(v.stav(&c).stiahnute);
        c.cast = Some(3);
        assert!(v.stav(&c).prazdny());
    }

    #[test]
    fn chybne_subory_a_strop() {
        assert!(Subor::citaj(r#"{"format":"stav-titulov","verzia":1,"tituly":[]}"#, 0).is_err());
        assert!(Subor::citaj(r#"{"format":"stav-titulov","verzia":1,"zariadenie":"k7m2q9xd"}"#, 0).is_err());
        assert!(
            !platne_zariadenie("PC-DOMA1") && !platne_zariadenie("k7m2") && platne_zariadenie("k7m2q9xd")
        );
        // séria a časť aj z kľúča časti
        let t = r#"{"format":"stav-titulov","verzia":1,"zariadenie":"k7m2q9xd","tituly":[
            {"klucTitulu":"dolina|2019","klucCasti":"dolina|2019#3x7","pozrete":{"ano":true,"zmenene":1}}]}"#;
        let s = citaj(t);
        assert_eq!((s.tituly[0].cast(), s.tituly[0].druh), ((Some(3), Some(7)), Some(DruhTitulu::Serial)));
        let mut s = Subor { zariadenie: "aaaaaaaa".into(), ..Subor::default() };
        for i in 0..NAJVIAC_TITULOV as i64 + 1 {
            s.tituly.push(StavTitulu {
                kluc: Some(format!("t{i}|2000")),
                pozrete: Some(Znacka { ano: i != 9, zmenene: 100 + i }),
                ..StavTitulu::default()
            });
        }
        s.orez();
        assert_eq!(s.tituly.len(), NAJVIAC_TITULOV);
        assert!(!s.tituly.iter().any(|t| t.kluc.as_deref() == Some("t9|2000")), "najprv zrušené");
    }
}
