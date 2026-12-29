//! **Katalóg Xtream** – čo služba ponúka: kategórie a zoznamy filmov, seriálov a staníc s archívom
//! (`tv_archive`), podrobnosti filmu a diely seriálu, program EPG stanice. Rozbor odpovedí je z `lyra-iptv`
//! (`lyra_iptv::xtream`, `orchidea_media::xtream`); tu je poradie požiadaviek a vyrovnávacia pamäť ([`Pamat`]).
//!
//! Akcie `player_api.php`: bez akcie (účet), `get_vod_categories`, `get_vod_streams`, `get_vod_info`,
//! `get_series_categories`, `get_series`, `get_series_info`, `get_live_streams`, program
//! `get_simple_data_table` (celý program stanice, aj dni archívu) a bez neho `get_short_epg`. Rozhranie Xtream
//! nemá normu – je to zaužívaná prax; hypotézy sú označené **\[H\]**.
//!
//! **Šetrnosť:** požiadavky idú po jednej (jedno spojenie); zoznamy a program sa berú z pamäte, kým nie sú
//! staršie ako 12 h alebo kým vlastník nedá „Obnoviť zoznamy“ ([`Katalog::obnov_vsetko`]). Účet sa overuje
//! vždy zo servera a nikdy sa neukladá. Medzi požiadavkami je rozostup [`ROZOSTUP`]; keď server povie „pomaly“
//! (429, 503), katalóg sa ho [`PRVY_POKOJ_S`] (pri opakovaní dvojnásobok až do hodiny) na nič nepýta.

use crate::pamat::{Pamat, Riadok};
use crate::siet::SietOrchidea;
use crate::ucet::Ucet;
use lyra_iptv::xtream::{
    DruhObsahu, rozober_detail_filmu, rozober_detail_serialu, rozober_filmy, rozober_kratke_epg,
    rozober_serialy,
};
use lyra_iptv::{Chyba, DielXtream, FilmXtream, KategoriaXtream, PrihlasenieXtream, Relacia};
use orchidea_media::json::{self, Json};
use std::path::Path;

/// Najväčšia odpoveď JSON (zoznam všetkých filmov veľkej služby má desiatky MB).
pub const NAJVIAC_JSON: usize = 48 << 20;
/// Najmenší rozostup medzi požiadavkami na server.
pub const ROZOSTUP: std::time::Duration = std::time::Duration::from_millis(250);
/// Prvý pokoj po odpovedi 429 alebo 503 a najdlhší pokoj (sekundy).
pub const PRVY_POKOJ_S: i64 = 120;
pub const NAJDLHSI_POKOJ_S: i64 = 3600;
/// Koľko relácií žiadať v krátkom programe, keď služba nemá `get_simple_data_table`.
const KRATKY_PROGRAM: &str = "1000";

/// Stav účtu po overení – len to, čo aplikácia potrebuje (nič z toho nejde do denníka).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StavUctu {
    /// koniec predplatného (sekundy od 1970); `None` = neobmedzene alebo neuvedené
    pub aktivny_do: Option<i64>,
    /// všetky spojenia účtu sú práve obsadené (iné prehrávanie) – sťahovanie môže zlyhať
    pub obsadeny: bool,
    /// posun miestneho času servera voči UTC v minútach (`time_now` − `timestamp_now`, po 15 min) **\[H\]**
    pub posun_servera_min: Option<i32>,
    /// služba dáva živé stanice len ako HLS, nie súvislý prúd
    pub len_hls: bool,
}

/// Seriál v zozname.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Serial {
    pub id: u64,
    pub meno: String,
    /// rok alebo dátum vydania, ako ho služba poslala
    pub rok: Option<String>,
    /// adresa obalu (H469 – plagát v mriežke; len adresa bez prihlasovacích údajov)
    pub obal: Option<String>,
    pub hodnotenie: Option<f64>,
    /// posledná zmena, zvyčajne nový diel (sekundy od 1970)
    pub zmenene: Option<i64>,
    pub tmdb: Option<String>,
    pub zaner: Option<String>,
    pub kategorie: Vec<String>,
}

/// **H469:** živá stanica (všetky, aj bez archívu) – Živá TV v okne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StanicaKatalogu {
    pub id: u64,
    /// poradové číslo služby (`num`)
    pub cislo: Option<u32>,
    pub meno: String,
    /// `category_id` (prvé je hlavné)
    pub kategorie: Vec<String>,
    /// adresa loga (len bez prihlasovacích údajov)
    pub logo: Option<String>,
    /// dni archívu (0 = bez archívu)
    pub archiv_dni: u32,
    /// H476: `epg_channel_id` (prevod relácie archívu na účet na sťahovanie na inom serveri)
    pub epg_id: Option<String>,
}

/// **H469:** údaje seriálu pre detail (z `get_series_info`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InfoSerialu {
    pub popis: Option<String>,
    pub zaner: Option<String>,
    pub herci: Option<String>,
    pub reziser: Option<String>,
    pub datum: Option<String>,
    pub hodnotenie: Option<f64>,
    pub obal: Option<String>,
    /// adresa obrázka na pozadie (len bez prihlasovacích údajov)
    pub pozadie: Option<String>,
    pub tmdb: Option<String>,
}

/// Stanica s archívom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StanicaArchivu {
    pub id: u64,
    pub meno: String,
    /// koľko dní dozadu je archív (`tv_archive_duration`)
    pub archiv_dni: u32,
}

/// Podrobnosti filmu na obrazovku.
#[derive(Debug, Clone, PartialEq)]
pub struct Film {
    pub film: FilmXtream,
    pub trvanie_s: Option<u32>,
    pub datum: Option<String>,
    pub zaner: Option<String>,
    /// jazyky zvuku z `info.audio` (ak ich služba dáva) **\[H\]**
    pub jazyky: Vec<String>,
    /// H469: popis, réžia, herci, hodnotenie a veľký plagát (detail v okne)
    pub popis: Option<String>,
    pub reziser: Option<String>,
    pub herci: Option<String>,
    pub hodnotenie: Option<f64>,
    pub plagat: Option<String>,
    pub krajina: Option<String>,
    pub povodny: Option<String>,
    /// adresa obrázka na pozadie (len bez prihlasovacích údajov)
    pub pozadie: Option<String>,
}

/// Diely seriálu.
#[derive(Debug, Clone, PartialEq)]
pub struct Diely {
    pub serial: String,
    pub diely: Vec<DielXtream>,
    /// H469: údaje seriálu pre detail
    pub info: InfoSerialu,
}

impl Diely {
    /// Čísla sérií v poradí.
    pub fn serie(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.diely.iter().map(|d| d.sezona).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Katalóg jedného účtu.
pub struct Katalog {
    klient: lyra_iptv::Klient,
    p: PrihlasenieXtream,
    pub pamat: Pamat,
    /// hodiny (skúšky ich môžu nahradiť)
    pub hodiny: fn() -> i64,
    /// počet požiadaviek na server od spustenia
    pub poziadaviek: u64,
    pokoj: Pokoj,
}

/// Šetrnosť k serveru: kedy išla posledná požiadavka a dokedy sa ho katalóg na nič nepýta.
#[derive(Debug, Default, Clone, Copy)]
struct Pokoj {
    posledna: Option<std::time::Instant>,
    do_: i64,
    odmietnuti: u32,
}

impl Pokoj {
    /// Server chce pokoj ešte teraz?
    fn plati(&self, teraz: i64) -> bool {
        teraz < self.do_
    }

    /// Koľko čakať pred ďalšou požiadavkou.
    fn cakaj(&self) -> std::time::Duration {
        self.posledna.map_or(std::time::Duration::ZERO, |t| ROZOSTUP.saturating_sub(t.elapsed()))
    }

    /// Výsledok požiadavky: 429 a 503 predĺžia pokoj na dvojnásobok, úspech ho zruší.
    fn vysledok(&mut self, stav: Option<u16>, teraz: i64) {
        self.posledna = Some(std::time::Instant::now());
        match stav {
            Some(429 | 503) => {
                let s = PRVY_POKOJ_S.saturating_mul(1 << self.odmietnuti.min(8)).min(NAJDLHSI_POKOJ_S);
                self.odmietnuti += 1;
                self.do_ = teraz + s;
            }
            None => *self = Pokoj { posledna: self.posledna, ..Pokoj::default() },
            Some(_) => {}
        }
    }
}

impl std::fmt::Debug for Katalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Katalog(požiadaviek {})", self.poziadaviek)
    }
}

// ---------------------------------------------------------------------------------------- prevody

fn t(o: Option<impl ToString>) -> String {
    o.map_or(String::new(), |v| v.to_string())
}

fn cislo<T: std::str::FromStr>(r: &Riadok, i: usize) -> Option<T> {
    r.get(i).filter(|v| !v.is_empty()).and_then(|v| v.parse().ok())
}

fn text(r: &Riadok, i: usize) -> Option<String> {
    r.get(i).filter(|v| !v.is_empty()).cloned()
}

fn r_kategoria(k: &KategoriaXtream) -> Riadok {
    vec![k.id.clone(), k.meno.clone()]
}

fn kategoria_r(r: &Riadok) -> Option<KategoriaXtream> {
    Some(KategoriaXtream { id: text(r, 0)?, meno: r.get(1)?.clone(), rodic: None })
}

fn r_film(f: &FilmXtream) -> Riadok {
    vec![f.id.to_string(), f.meno.clone(), t(f.rok), t(f.pripona.clone())]
}

fn film_r(r: &Riadok) -> Option<FilmXtream> {
    Some(crate::rozpracovane::film(cislo(r, 0)?, r.get(1)?, cislo(r, 2), text(r, 3)))
}

/// Hodnoty oddelené čiarkou.
fn zoznam_z_textu(r: &Riadok, i: usize) -> Vec<String> {
    text(r, i).map(|k| k.split(',').map(str::to_string).collect()).unwrap_or_default()
}

fn r_serial(s: &Serial) -> Riadok {
    vec![
        s.id.to_string(),
        s.meno.clone(),
        t(s.rok.clone()),
        t(s.obal.clone()),
        t(s.hodnotenie),
        t(s.zmenene),
        t(s.tmdb.clone()),
        t(s.zaner.clone()),
        s.kategorie.join(","),
    ]
}

fn serial_r(r: &Riadok) -> Option<Serial> {
    Some(Serial {
        id: cislo(r, 0)?,
        meno: r.get(1)?.clone(),
        rok: text(r, 2),
        obal: text(r, 3),
        hodnotenie: cislo(r, 4),
        zmenene: cislo(r, 5),
        tmdb: text(r, 6),
        zaner: text(r, 7),
        kategorie: zoznam_z_textu(r, 8),
    })
}

fn r_stanica_katalogu(s: &StanicaKatalogu) -> Riadok {
    vec![
        s.id.to_string(),
        t(s.cislo),
        s.meno.clone(),
        s.kategorie.join(","),
        t(s.logo.clone()),
        s.archiv_dni.to_string(),
        t(s.epg_id.clone()),
    ]
}

fn stanica_katalogu_r(r: &Riadok) -> Option<StanicaKatalogu> {
    Some(StanicaKatalogu {
        id: cislo(r, 0)?,
        cislo: cislo(r, 1),
        meno: r.get(2)?.clone(),
        kategorie: zoznam_z_textu(r, 3),
        logo: text(r, 4),
        archiv_dni: cislo(r, 5).unwrap_or(0),
        epg_id: text(r, 6),
    })
}

/// H469: adresa obrázka bez prihlasovacích údajov účtu (meno ani heslo v nej nie sú) – inak sa nikam neuloží.
fn bez_tajomstiev(adresa: Option<String>, p: &PrihlasenieXtream) -> Option<String> {
    let a = adresa?;
    let obsahuje = |x: &str| !x.is_empty() && a.contains(x);
    (!obsahuje(&p.heslo) && !(p.meno.len() >= 3 && obsahuje(&p.meno))).then_some(a)
}

fn r_stanica(s: &StanicaArchivu) -> Riadok {
    vec![s.id.to_string(), s.meno.clone(), s.archiv_dni.to_string()]
}

fn stanica_r(r: &Riadok) -> Option<StanicaArchivu> {
    Some(StanicaArchivu { id: cislo(r, 0)?, meno: r.get(1)?.clone(), archiv_dni: cislo(r, 2)? })
}

/// H473: riadok relácie – aj opis, podnázov, kategórie a epizóda (TV program); staršie riadky majú len 4 polia.
pub(crate) fn r_relacia(x: &Relacia) -> Riadok {
    vec![
        x.zaciatok.to_string(),
        t(x.koniec),
        x.nazov.clone(),
        u8::from(x.archiv).to_string(),
        t(x.popis.clone()),
        t(x.podnazov.clone()),
        x.kategorie.join("\u{1f}"),
        t(x.epizoda.clone()),
    ]
}

/// Relácia z poľa údajov (z programu aj z pamäte).
pub fn relacia(zaciatok: i64, koniec: Option<i64>, nazov: &str, archiv: bool) -> Relacia {
    Relacia {
        kanal: String::new(),
        zaciatok,
        koniec,
        nazov: nazov.to_string(),
        podnazov: None,
        popis: None,
        kategorie: Vec::new(),
        epizoda: None,
        ikona: None,
        archiv,
    }
}

pub(crate) fn relacia_r(r: &Riadok) -> Option<Relacia> {
    let mut x = relacia(cislo(r, 0)?, cislo(r, 1), r.get(2)?, r.get(3).is_some_and(|v| v == "1"));
    x.popis = text(r, 4);
    x.podnazov = text(r, 5);
    x.kategorie = text(r, 6).map(|k| k.split('\u{1f}').map(str::to_string).collect()).unwrap_or_default();
    x.epizoda = text(r, 7);
    Some(x)
}

fn r_diel(d: &DielXtream) -> Riadok {
    vec![
        d.id.clone(),
        d.sezona.to_string(),
        t(d.cislo),
        d.meno.clone(),
        t(d.pripona.clone()),
        t(d.trvanie_s),
        t(d.popis.clone()),
        t(d.datum.clone()),
        t(d.obrazok.clone()),
    ]
}

/// Diel z polí (z pamäte aj z rozpracovaných sťahovaní).
pub fn diel(
    id: &str,
    sezona: u32,
    cislo_dielu: Option<u32>,
    meno: &str,
    pripona: Option<String>,
) -> DielXtream {
    DielXtream {
        id: id.to_string(),
        sezona,
        cislo: cislo_dielu,
        meno: meno.to_string(),
        pripona,
        popis: None,
        obrazok: None,
        datum: None,
        trvanie_s: None,
        hodnotenie: None,
        pridane: None,
    }
}

fn diel_r(r: &Riadok) -> Option<DielXtream> {
    let mut d = diel(&text(r, 0)?, cislo(r, 1)?, cislo(r, 2), r.get(3)?, text(r, 4));
    d.trvanie_s = cislo(r, 5);
    d.popis = text(r, 6);
    d.datum = text(r, 7);
    d.obrazok = text(r, 8);
    Some(d)
}

/// Posun času servera z odpovede účtu: `server_info.time_now` (miestny čas `RRRR-MM-DD hh:mm:ss`) mínus
/// `timestamp_now` (UTC), zaokrúhlený na 15 min **\[H\]**.
pub fn posun_servera(odpoved: &[u8]) -> Option<i32> {
    let j = json::rozober(odpoved).ok()?;
    let s = j.kluc("server_info")?;
    let utc = s.kluc("timestamp_now").and_then(Json::cele_so_znamienkom)?;
    let miestny = s.kluc("time_now").and_then(Json::text)?;
    let (d, c) = miestny.trim().split_once(' ')?;
    let d: Vec<i64> = d.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let c: Vec<i64> = c.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let ([r, m, den], [h, min, sek]) = (d.as_slice(), c.as_slice()) else { return None };
    if !(1..=12).contains(m) || !(1..=31).contains(den) {
        return None;
    }
    let miestny = orchidea_pomocky::datum::dni_z_datumu(*r, *m as u32, *den as u32) * 86_400
        + h * 3600
        + min * 60
        + sek;
    let posun = ((miestny - utc) as f64 / 900.0).round() as i64 * 15;
    (posun.abs() <= 14 * 60).then_some(posun as i32)
}

/// Jazyky zvuku z `get_vod_info` (`info.audio` – objekt alebo pole, `tags.language`) **\[H\]**.
pub fn jazyky_zvuku(odpoved: &[u8]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let Ok(j) = json::rozober(odpoved) else { return v };
    let Some(a) = j.kluc("info").and_then(|i| i.kluc("audio")) else { return v };
    let prvky = match a {
        Json::Pole(_) => a.prvky(),
        Json::Objekt(_) => vec![a],
        _ => Vec::new(),
    };
    for x in prvky {
        if let Some(l) = x.kluc("tags").and_then(|t| t.kluc("language")).and_then(Json::neprazdny_text)
            && !v.contains(&l)
        {
            v.push(l);
        }
    }
    v
}

// ------------------------------------------------------------------------------------------ katalóg

impl Katalog {
    /// Katalóg účtu cez sieť aplikácie; pamäť v priečinku `pamat`.
    pub fn novy(ucet: &Ucet, pamat: &Path) -> Katalog {
        Katalog {
            klient: lyra_iptv::Klient::novy(Box::new(SietOrchidea::nova())),
            p: ucet.prihlasenie(),
            pamat: Pamat::nova(pamat, ucet.odtlacok()),
            hodiny: crate::system::teraz,
            poziadaviek: 0,
            pokoj: Pokoj::default(),
        }
    }

    pub fn prihlasenie(&self) -> &PrihlasenieXtream {
        &self.p
    }

    /// Všetky zoznamy sa pri ďalšom použití vezmú zo servera (príkaz vlastníka).
    pub fn obnov_vsetko(&mut self) {
        self.pamat.najskor = (self.hodiny)() + 1;
    }

    fn api(&mut self, akcia: Option<&str>, parametre: &[(&str, &str)]) -> Result<Vec<u8>, Chyba> {
        // overenie účtu je výslovný príkaz vlastníka – ide aj v čase pokoja
        if akcia.is_some() && self.pokoj.plati((self.hodiny)()) {
            return Err(Chyba::Stav(429));
        }
        std::thread::sleep(self.pokoj.cakaj());
        self.poziadaviek += 1;
        let a = self.p.adresa_api(akcia, parametre);
        let r = self.klient.otvor_zoznam(&a);
        let stav = match &r {
            Err(Chyba::Stav(s)) => Some(*s),
            Err(_) => Some(0),
            Ok(_) => None,
        };
        self.pokoj.vysledok(stav, (self.hodiny)());
        match r {
            Ok(mut o) => o.cele(NAJVIAC_JSON),
            Err(Chyba::Stav(401 | 403)) => Err(Chyba::Prihlasenie(None)),
            Err(e) => Err(e),
        }
    }

    /// Zoznam z pamäte, inak zo servera (a uloží sa).
    fn zoznam<T>(
        &mut self,
        meno: &str,
        zo_servera: impl FnOnce(&mut Self) -> Result<Vec<T>, Chyba>,
        do_riadku: fn(&T) -> Riadok,
        z_riadku: fn(&Riadok) -> Option<T>,
    ) -> Result<Vec<T>, Chyba> {
        let teraz = (self.hodiny)();
        if let Some(r) = self.pamat.nacitaj(meno, teraz) {
            return Ok(r.iter().filter_map(z_riadku).collect());
        }
        let riadky: Vec<Riadok> = zo_servera(self)?.iter().map(do_riadku).collect();
        // neúspešný zápis pamäte nie je chyba – nabudúce sa zoznam len stiahne znova
        let _ = self.pamat.uloz(meno, teraz, &riadky);
        // vždy cez riadky – zo servera aj z pamäte je výsledok rovnaký
        Ok(riadky.iter().filter_map(z_riadku).collect())
    }

    /// Overenie účtu (vždy zo servera, nič sa neukladá). Odmietnutý alebo neaktívny účet →
    /// [`Chyba::Prihlasenie`].
    pub fn over_ucet(&mut self) -> Result<StavUctu, Chyba> {
        let b = self.api(None, &[])?;
        let u = orchidea_media::xtream::rozober_ucet(&b)?;
        let aktivny = u.stav.as_deref().is_none_or(|s| s.eq_ignore_ascii_case("active"));
        if !u.prihlaseny || !aktivny {
            return Err(Chyba::Prihlasenie(u.stav));
        }
        let obsadeny =
            matches!((u.aktivnych_spojeni, u.najviac_spojeni), (Some(a), Some(n)) if n > 0 && a >= n);
        let len_hls = u.pripona() == "m3u8";
        Ok(StavUctu { aktivny_do: u.plati_do, obsadeny, posun_servera_min: posun_servera(&b), len_hls })
    }

    /// Kategórie filmov, seriálov alebo živých staníc.
    pub fn kategorie(&mut self, druh: DruhObsahu) -> Result<Vec<KategoriaXtream>, Chyba> {
        let meno = match druh {
            DruhObsahu::Filmy => "kategorie-filmy",
            DruhObsahu::Serialy => "kategorie-serialy",
            DruhObsahu::Zive => "kategorie-zive",
        };
        self.zoznam(
            meno,
            |k| Ok(orchidea_media::xtream::rozober_kategorie(&k.api(Some(druh.akcia_kategorii()), &[])?)?),
            r_kategoria,
            kategoria_r,
        )
    }

    /// Filmy kategórie (`None` = všetky – na hľadanie).
    pub fn filmy(&mut self, kategoria: Option<&str>) -> Result<Vec<FilmXtream>, Chyba> {
        let meno = format!("filmy-{}", kategoria.unwrap_or("vsetky"));
        let par: Vec<(&str, &str)> = kategoria.map(|k| ("category_id", k)).into_iter().collect();
        self.zoznam(
            &meno,
            |k| {
                let p = k.p.clone();
                let mut v = rozober_filmy(&k.api(Some("get_vod_streams"), &par)?)?;
                for f in &mut v {
                    f.plagat = bez_tajomstiev(f.plagat.take(), &p);
                }
                Ok(v)
            },
            |f| {
                let mut r = r_film(f);
                r.extend([t(f.plagat.clone()), t(f.hodnotenie), t(f.pridane), t(f.tmdb.clone())]);
                r.push(f.kategorie.join(","));
                r
            },
            |r| {
                let mut f = film_r(r)?;
                f.plagat = text(r, 4);
                f.hodnotenie = cislo(r, 5);
                f.pridane = cislo(r, 6);
                f.tmdb = text(r, 7);
                f.kategorie = zoznam_z_textu(r, 8);
                Some(f)
            },
        )
    }

    /// Seriály kategórie (`None` = všetky).
    pub fn serialy(&mut self, kategoria: Option<&str>) -> Result<Vec<Serial>, Chyba> {
        let meno = format!("serialy-{}", kategoria.unwrap_or("vsetky"));
        let par: Vec<(&str, &str)> = kategoria.map(|k| ("category_id", k)).into_iter().collect();
        self.zoznam(
            &meno,
            |k| {
                let p = k.p.clone();
                let v = rozober_serialy(&k.api(Some("get_series"), &par)?)?;
                Ok(v.into_iter()
                    .map(|s| Serial {
                        id: s.id,
                        meno: s.meno,
                        rok: s.datum,
                        obal: bez_tajomstiev(s.obal, &p),
                        hodnotenie: s.hodnotenie,
                        zmenene: s.zmenene,
                        tmdb: s.tmdb,
                        zaner: s.zaner,
                        kategorie: s.kategorie,
                    })
                    .collect())
            },
            r_serial,
            serial_r,
        )
    }

    /// Živé stanice, ktoré majú archív (`tv_archive` = 1, `tv_archive_duration` > 0).
    pub fn stanice_s_archivom(&mut self) -> Result<Vec<StanicaArchivu>, Chyba> {
        self.zoznam(
            "stanice-archiv",
            |k| {
                let v = orchidea_media::xtream::rozober_stanice(&k.api(Some("get_live_streams"), &[])?)?;
                Ok(v.into_iter()
                    .filter_map(|s| {
                        let dni = s.archiv_dni.filter(|&d| d > 0)?;
                        Some(StanicaArchivu { id: s.id, meno: s.meno, archiv_dni: dni })
                    })
                    .collect())
            },
            r_stanica,
            stanica_r,
        )
    }

    /// Podrobnosti filmu (rok, dĺžka, jazyky); prípona a rok zo zoznamu sa doplnia, ak ich detail nemá.
    pub fn film(&mut self, f: &FilmXtream) -> Result<Film, Chyba> {
        let id = f.id;
        let zaklad = f.clone();
        let v = self.zoznam(
            &format!("film-{id}"),
            |k| {
                let b = k.api(Some("get_vod_info"), &[("vod_id", &id.to_string())])?;
                let d = rozober_detail_filmu(&b, id)?;
                let mut film = d.film;
                film.pripona = film.pripona.or(zaklad.pripona.clone());
                film.rok = film.rok.or(zaklad.rok);
                film.tmdb = film.tmdb.or(zaklad.tmdb.clone());
                if film.meno.starts_with("Film ") && !zaklad.meno.is_empty() {
                    film.meno = zaklad.meno.clone();
                }
                let plagat = bez_tajomstiev(d.plagat_velky.or(film.plagat.clone()), &k.p);
                Ok(vec![Film {
                    trvanie_s: d.trvanie_s,
                    datum: d.datum,
                    zaner: d.zaner,
                    jazyky: jazyky_zvuku(&b),
                    popis: d.popis,
                    reziser: d.reziser,
                    herci: d.herci,
                    hodnotenie: film.hodnotenie.or(zaklad.hodnotenie),
                    plagat,
                    krajina: d.krajina,
                    povodny: d.povodny,
                    pozadie: bez_tajomstiev(d.pozadia.into_iter().next(), &k.p),
                    film,
                }])
            },
            |f| {
                let mut r = r_film(&f.film);
                r.extend([t(f.trvanie_s), t(f.datum.clone()), t(f.zaner.clone()), f.jazyky.join(",")]);
                // H469: ďalšie polia na koniec (staršie riadky pamäte ich nemajú)
                r.extend([
                    t(f.popis.clone()),
                    t(f.reziser.clone()),
                    t(f.herci.clone()),
                    t(f.hodnotenie),
                    t(f.plagat.clone()),
                    t(f.film.tmdb.clone()),
                    t(f.krajina.clone()),
                    t(f.pozadie.clone()),
                    t(f.povodny.clone()),
                ]);
                r
            },
            |r| {
                Some(Film {
                    film: FilmXtream { tmdb: text(r, 13), ..film_r(r)? },
                    trvanie_s: cislo(r, 4),
                    datum: text(r, 5),
                    zaner: text(r, 6),
                    jazyky: zoznam_z_textu(r, 7),
                    popis: text(r, 8),
                    reziser: text(r, 9),
                    herci: text(r, 10),
                    hodnotenie: cislo(r, 11),
                    plagat: text(r, 12),
                    krajina: text(r, 14),
                    pozadie: text(r, 15),
                    povodny: text(r, 16),
                })
            },
        )?;
        v.into_iter().next().ok_or_else(|| Chyba::Odpoved("get_vod_info: prázdne".into()))
    }

    /// Diely seriálu (a údaje seriálu pre detail).
    pub fn diely(&mut self, s: &Serial) -> Result<Diely, Chyba> {
        let id = s.id;
        let (meno, zo_zoznamu) = (s.meno.clone(), s.tmdb.clone());
        // prvý riadok nesie meno a údaje seriálu (prázdne id), ďalšie diely
        let v = self.zoznam(
            &format!("serial-{id}"),
            |k| {
                let d = rozober_detail_serialu(
                    &k.api(Some("get_series_info"), &[("series_id", &id.to_string())])?,
                    id,
                )?;
                let x = d.serial;
                let tmdb = x.tmdb.or(zo_zoznamu);
                let info = InfoSerialu {
                    popis: x.popis,
                    zaner: x.zaner,
                    herci: x.herci,
                    reziser: x.reziser,
                    datum: x.datum,
                    hodnotenie: x.hodnotenie,
                    obal: bez_tajomstiev(x.obal, &k.p),
                    pozadie: bez_tajomstiev(x.pozadia.into_iter().next(), &k.p),
                    tmdb,
                };
                let meno = if x.meno.starts_with("Seriál ") { meno } else { x.meno };
                let mut v = vec![Err((meno, info))];
                let mut diely = d.diely;
                for d in &mut diely {
                    d.obrazok = bez_tajomstiev(d.obrazok.take(), &k.p);
                }
                v.extend(diely.into_iter().map(Ok));
                Ok(v)
            },
            |x: &Result<DielXtream, (String, InfoSerialu)>| match x {
                Ok(d) => r_diel(d),
                Err((m, i)) => vec![
                    String::new(),
                    m.clone(),
                    t(i.popis.clone()),
                    t(i.zaner.clone()),
                    t(i.herci.clone()),
                    t(i.reziser.clone()),
                    t(i.datum.clone()),
                    t(i.hodnotenie),
                    t(i.obal.clone()),
                    t(i.pozadie.clone()),
                    t(i.tmdb.clone()),
                ],
            },
            |r| {
                if r.first().is_some_and(String::is_empty) {
                    let info = InfoSerialu {
                        popis: text(r, 2),
                        zaner: text(r, 3),
                        herci: text(r, 4),
                        reziser: text(r, 5),
                        datum: text(r, 6),
                        hodnotenie: cislo(r, 7),
                        obal: text(r, 8),
                        pozadie: text(r, 9),
                        tmdb: text(r, 10),
                    };
                    Some(Err((r.get(1)?.clone(), info)))
                } else {
                    diel_r(r).map(Ok)
                }
            },
        )?;
        let mut serial = s.meno.clone();
        let mut info = InfoSerialu::default();
        let mut diely = Vec::new();
        for x in v {
            match x {
                Ok(d) => diely.push(d),
                Err((m, i)) => {
                    serial = m;
                    info = i;
                }
            }
        }
        Ok(Diely { serial, diely, info })
    }

    /// **H469:** všetky živé stanice (Živá TV v okne) – z pamäte, inak `get_live_streams`.
    pub fn stanice(&mut self) -> Result<Vec<StanicaKatalogu>, Chyba> {
        self.zoznam(
            "stanice-vsetky",
            |k| {
                let p = k.p.clone();
                let v = orchidea_media::xtream::rozober_stanice(&k.api(Some("get_live_streams"), &[])?)?;
                Ok(v.into_iter()
                    .map(|s| StanicaKatalogu {
                        id: s.id,
                        cislo: s.cislo,
                        meno: s.meno,
                        kategorie: s.kategorie,
                        logo: bez_tajomstiev(s.logo, &p),
                        archiv_dni: s.archiv_dni.unwrap_or(0),
                        epg_id: s.epg_id,
                    })
                    .collect())
            },
            r_stanica_katalogu,
            stanica_katalogu_r,
        )
    }

    /// **H469:** krátky program stanice (teraz a ďalej): z celého programu v pamäti, keď je (server sa nepýta),
    /// inak `get_short_epg` – pamätá si ho volajúci.
    pub fn kratky_program(&mut self, stream_id: u64) -> Result<Vec<Relacia>, Chyba> {
        let teraz = (self.hodiny)();
        if let Some(r) = self.pamat.nacitaj(&format!("epg-{stream_id}"), teraz) {
            let v: Vec<Relacia> = r.iter().filter_map(relacia_r).collect();
            if v.iter().any(|r| r.koniec.is_some_and(|k| k > teraz)) {
                return Ok(v);
            }
        }
        let b = self.api(Some("get_short_epg"), &[("stream_id", &stream_id.to_string()), ("limit", "4")])?;
        let mut v = rozober_kratke_epg(&b)?;
        v.sort_by_key(|r| r.zaciatok);
        Ok(v)
    }

    /// **H469:** obrázok (plagát, logo) z adresy, najviac `najviac` bajtov – adresu dáva katalóg (bez hesla).
    pub fn obrazok(&mut self, adresa: &str, najviac: usize) -> Result<Vec<u8>, Chyba> {
        match self.klient.otvor(adresa) {
            Ok(mut o) => o.cele(najviac),
            Err(e) => Err(e),
        }
    }

    /// Program stanice: `get_simple_data_table` (celý program aj s dňami archívu), keď je prázdny,
    /// `get_short_epg`. Relácie zoradené podľa začiatku.
    pub fn program(&mut self, stream_id: u64) -> Result<Vec<Relacia>, Chyba> {
        let id = stream_id.to_string();
        self.zoznam(
            &format!("epg-{stream_id}"),
            |k| {
                let b = k.api(Some("get_simple_data_table"), &[("stream_id", &id)])?;
                let mut v = rozober_kratke_epg(&b).unwrap_or_default();
                if v.is_empty() {
                    let b = k.api(Some("get_short_epg"), &[("stream_id", &id), ("limit", KRATKY_PROGRAM)])?;
                    v = rozober_kratke_epg(&b)?;
                }
                v.sort_by_key(|r| r.zaciatok);
                v.dedup_by_key(|r| r.zaciatok);
                Ok(v)
            },
            r_relacia,
            relacia_r,
        )
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pokoj_po_odmietnuti() {
        let mut p = Pokoj::default();
        assert!(!p.plati(1000) && p.cakaj().is_zero());
        p.vysledok(Some(429), 1000);
        assert!(p.plati(1000 + PRVY_POKOJ_S - 1) && !p.plati(1000 + PRVY_POKOJ_S));
        assert!(!p.cakaj().is_zero() && p.cakaj() <= ROZOSTUP);
        // znova odmietnuté – dvojnásobok, najviac hodina
        p.vysledok(Some(503), 2000);
        assert!(p.plati(2000 + 2 * PRVY_POKOJ_S - 1));
        for _ in 0..40 {
            p.vysledok(Some(429), 3000);
        }
        assert!(p.plati(3000 + NAJDLHSI_POKOJ_S - 1) && !p.plati(3000 + NAJDLHSI_POKOJ_S));
        // iná chyba pokoj nemení, úspech ho zruší
        p.vysledok(Some(404), 3000);
        assert!(p.plati(3001));
        p.vysledok(None, 3000);
        assert!(!p.plati(3001) && p.odmietnuti == 0);
    }

    #[test]
    fn posun_a_jazyky() {
        let b = br#"{"user_info":{"auth":1},"server_info":{"timestamp_now":1798300000,"time_now":"2026-12-26 18:00:00"}}"#;
        // 1798300000 = 2026-12-26 15:46:40 UTC → miestny čas o 2 h 13 min 20 s viac → 135 min (po 15)
        assert_eq!(posun_servera(b), Some(135));
        let b = br#"{"server_info":{"timestamp_now":1798300000,"time_now":"2026-12-26 16:46:40"}}"#;
        assert_eq!(posun_servera(b), Some(60));
        assert_eq!(posun_servera(br#"{"server_info":{}}"#), None);
        let b = br#"{"info":{"audio":{"codec_name":"aac","tags":{"language":"slo"}}}}"#;
        assert_eq!(jazyky_zvuku(b), ["slo"]);
        let b =
            br#"{"info":{"audio":[{"tags":{"language":"cze"}},{"tags":{"language":"eng"}},{"tags":{}}]}}"#;
        assert_eq!(jazyky_zvuku(b), ["cze", "eng"]);
        assert!(jazyky_zvuku(br#"{"info":[]}"#).is_empty());
    }
}
