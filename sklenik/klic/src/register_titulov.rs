//! **H60 – register titulov** (vlákno A, 7. 12. 2026). Vlastník: „párovanie filmov je parádne, 1 záznam
//! informácie, ktoré sa zdieľajú“ – S3, Moje zoznamy, IPTV, doplnky (neskôr aj S2) majú o tom istom filme **jeden
//! záznam**: identifikátor TMDB (film a seriál zvlášť – TMDB má pre ne oddelené čísla), IMDb `tt…`, id položky na
//! serveri S3 a cesta jej plagátu, vlastné id v službe sledovania, názov a rok.
//!
//! - **Kde:** 2. oddiel karty, `ORCHIDEA/REGISTER/TITULY.TXT` (text UTF-8, riadok na titul, polia oddelené
//!   tabulátorom – čitateľný na počítači). Bez 2. oddielu len v pamäti procesu (ako doteraz – nič sa neukladá).
//! - **Kto píše:** Moje zoznamy (S3) po spárovaní titulov zoznamu s knižnicou servera S3 – párovanie sa tak pamätá
//!   a plagát toho istého filmu má vo všetkých aplikáciách **jeden kľúč** ([`Titul::kluc_plagatu`] → služba
//!   plagátov stiahne obrázok raz). **Kto číta:** S3 (kľúč plagátu položky, ktorej plagát je ten spárovaný), doplnky
//!   (`tt…` → kľúč TMDB, ak ho register pozná).
//! - **Nikdy sa preň nič nepýta** – zapisuje sa len to, čo aplikácie aj tak dostali (žiadna požiadavka navyše;
//!   H64: odpoveď API TMDB, ktorú si služba plagátov aj tak vypýtala pre plagát na obrazovke).
//! - Najviac [`NAJVIAC_TITULOV`] záznamov; nad limit preč najdlhšie nevidené. Do záznamu (denníka) len počty.
//! - **H64 – plagát podľa jazyka** (7. 12. 2026): služba plagátov sa pri titule s TMDB id (a kľúčom TMDB vlastníka)
//!   **raz** spýta API TMDB a výsledok zapíše sem ([`Titul::plagat`] – cesta súboru TMDB a jazyk `cs`/`sk`/`en`/
//!   originál, alebo „žiadny vhodný“ s dňom) aj s pôvodným jazykom titulu ([`Titul::jazyk`]). Potom už len obrázkový
//!   server a karta – aj po reštarte. Súbor verzie 2 (dva nové stĺpce); verzia 1 sa prečíta.

use std::collections::HashMap;
use std::io;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::s3::MiestoS3;

/// Priečinok registra v spoločnom priečinku 2. oddielu.
pub const PRIECINOK: &str = "ORCHIDEA/REGISTER";
/// Súbor registra.
const SUBOR: &str = "TITULY.TXT";
/// Prvý riadok súboru – verzia formátu (H64: 2 – stĺpce `jazyk` a `plagat`).
const HLAVICKA: &str = "ORCHIDEA register titulov 2";
/// Prvý riadok súboru verzie 1 (pred H64 – prečíta sa, zapíše sa už verzia 2).
const HLAVICKA_1: &str = "ORCHIDEA register titulov 1";
/// Popis stĺpcov (druhý riadok).
const STLPCE: &str = "# tmdb\timdb\ts3\ts3_plagat\tsledovanie\trok\tvidene\tjazyk\tplagat\tnazov";
/// Najviac titulov v registri (≈ 100 B na riadok → 2 MB).
pub const NAJVIAC_TITULOV: usize = 20_000;

/// Jeden film alebo seriál.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Titul {
    /// (seriál, id v TMDB)
    pub tmdb: Option<(bool, u64)>,
    /// `tt…`
    pub imdb: Option<String>,
    /// id položky na serveri S3
    pub s3: Option<String>,
    /// cesta plagátu položky S3 bez podpisu (plagát S3 sa smie zdieľať len vtedy, keď je to tento obrázok)
    pub s3_plagat: Option<String>,
    /// vlastné id v službe sledovania
    pub sledovanie: Option<String>,
    pub nazov: String,
    pub rok: Option<u32>,
    /// deň (dni od 1970) posledného zápisu alebo použitia
    pub videne: u64,
    /// H64: pôvodný jazyk titulu (ISO 639-1 z TMDB `original_language`, napr. `ja`)
    pub jazyk: Option<String>,
    /// H64: plagát vybraný podľa jazyka (API TMDB – raz na titul)
    pub plagat: Option<PlagatTitulu>,
}

/// **H64:** výsledok výberu plagátu titulu podľa jazyka (cs → sk → en → pôvodný jazyk titulu; bez textu ani iný
/// jazyk nikdy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlagatTitulu {
    /// cesta súboru na obrázkovom serveri TMDB (`/abc.jpg`) a jazyk plagátu
    Vybrany { jazyk: String, cesta: String },
    /// TMDB nemá plagát v žiadnom z týchto jazykov – deň otázky (po čase sa spýta znova)
    Ziadny { den: u64 },
}

impl PlagatTitulu {
    /// Stĺpec súboru: `cs:/abc.jpg`, `ziadny:20430`.
    fn text(&self) -> String {
        match self {
            PlagatTitulu::Vybrany { jazyk, cesta } => format!("{jazyk}:{cesta}"),
            PlagatTitulu::Ziadny { den } => format!("ziadny:{den}"),
        }
    }

    fn z_textu(t: &str) -> Option<PlagatTitulu> {
        let (a, b) = t.split_once(':')?;
        if a == "ziadny" {
            return b.parse().ok().map(|den| PlagatTitulu::Ziadny { den });
        }
        (je_jazyk(a) && je_cesta_tmdb(b))
            .then(|| PlagatTitulu::Vybrany { jazyk: a.to_string(), cesta: b.to_string() })
    }
}

/// H64: kód jazyka ISO 639-1 (dve malé písmená).
pub fn je_jazyk(j: &str) -> bool {
    j.len() == 2 && j.bytes().all(|b| b.is_ascii_lowercase())
}

/// H64: cesta súboru obrázkového servera TMDB (`/abc.jpg` – písmená, číslice, `.`, `_`, `-`).
pub fn je_cesta_tmdb(c: &str) -> bool {
    c.strip_prefix('/').is_some_and(|s| {
        !s.is_empty()
            && s.len() <= 100
            && !s.starts_with('.')
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    })
}

impl Titul {
    /// Kľúč plagátu služby plagátov: TMDB, inak IMDb ([`crate::plagaty::titul_tmdb`], `titul_imdb`).
    pub fn kluc_plagatu(&self) -> Option<String> {
        match (self.tmdb, &self.imdb) {
            (Some((serial, id)), _) => crate::plagaty::titul_tmdb(serial, &id.to_string()),
            (None, Some(i)) => crate::plagaty::titul_imdb(i),
            _ => None,
        }
    }

    fn riadok(&self) -> String {
        let p = |o: Option<&str>| o.map_or("-".to_string(), |t| t.replace(['\t', '\n', '\r'], " "));
        let tmdb = self.tmdb.map(|(s, id)| format!("{}:{id}", if s { "tv" } else { "film" }));
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p(tmdb.as_deref()),
            p(self.imdb.as_deref()),
            p(self.s3.as_deref()),
            p(self.s3_plagat.as_deref()),
            p(self.sledovanie.as_deref()),
            self.rok.map_or("-".into(), |r| r.to_string()),
            self.videne,
            p(self.jazyk.as_deref()),
            p(self.plagat.as_ref().map(PlagatTitulu::text).as_deref()),
            p(Some(&self.nazov)),
        )
    }

    /// Riadok súboru verzie 2 (10 stĺpcov) alebo 1 (8 stĺpcov – bez jazyka a plagátu).
    fn z_riadku(r: &str, verzia: u32) -> Option<Titul> {
        let c: Vec<&str> = r.split('\t').collect();
        let (tmdb, imdb, s3, s3_plagat, sledovanie, rok, videne, jazyk, plagat, nazov) =
            match (verzia, c.as_slice()) {
                (2, [a, b, c, d, e, f, g, j, p, n]) => (a, b, c, d, e, f, g, Some(j), Some(p), n),
                (1, [a, b, c, d, e, f, g, n]) => (a, b, c, d, e, f, g, None, None, n),
                _ => return None,
            };
        let t = |x: &str| (x != "-" && !x.is_empty()).then(|| x.to_string());
        let tmdb = t(tmdb).and_then(|x| {
            let (d, id) = x.split_once(':')?;
            let id: u64 = id.parse().ok().filter(|&i| i > 0)?;
            match d {
                "film" => Some((false, id)),
                "tv" => Some((true, id)),
                _ => None,
            }
        });
        let titul = Titul {
            tmdb,
            imdb: t(imdb).filter(|i| crate::plagaty::titul_imdb(i).is_some()),
            s3: t(s3),
            s3_plagat: t(s3_plagat),
            sledovanie: t(sledovanie),
            nazov: t(nazov).unwrap_or_default(),
            rok: rok.parse().ok(),
            videne: videne.parse().unwrap_or(0),
            jazyk: jazyk.filter(|j| je_jazyk(j)).map(|j| j.to_string()),
            plagat: plagat.and_then(|p| PlagatTitulu::z_textu(p)),
        };
        (titul.tmdb.is_some() || titul.imdb.is_some()).then_some(titul)
    }
}

/// Register v pamäti s indexmi podľa TMDB, IMDb a id v S3.
#[derive(Debug, Default)]
pub struct Register {
    tituly: Vec<Titul>,
    tmdb: HashMap<(bool, u64), usize>,
    imdb: HashMap<String, usize>,
    s3: HashMap<String, usize>,
    /// zmenený od načítania (treba uložiť)
    zmeneny: bool,
}

impl Register {
    /// Register zo súboru (neznáma verzia alebo poškodené riadky sa preskočia).
    pub fn z_textu(t: &str) -> Register {
        let mut r = Register::default();
        let mut riadky = t.lines();
        let verzia = match riadky.next().map(str::trim) {
            Some(HLAVICKA) => 2,
            Some(HLAVICKA_1) => 1,
            _ => return r,
        };
        for t in riadky
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| Titul::z_riadku(l, verzia))
            .take(NAJVIAC_TITULOV)
        {
            r.vloz(t);
        }
        r.zmeneny = false;
        r
    }

    /// Text súboru.
    pub fn text(&self) -> String {
        let mut s = format!("{HLAVICKA}\n{STLPCE}\n");
        for t in &self.tituly {
            s += &t.riadok();
            s.push('\n');
        }
        s
    }

    pub fn pocet(&self) -> usize {
        self.tituly.len()
    }

    /// Titul podľa id položky na serveri S3.
    pub fn podla_s3(&self, id: &str) -> Option<&Titul> {
        self.s3.get(id).map(|&i| &self.tituly[i])
    }

    /// Kľúč plagátu položky S3 – len keď je jej titul v registri **a** `odkaz` je ten spárovaný plagát (pozadie,
    /// záber dielu ani fotka herca tej istej položky nie). `id` môže mať príponu obrazovky (`…#plagat`).
    pub fn kluc_plagatu_s3(&self, id: &str, odkaz: &str) -> Option<String> {
        let id = id.split('#').next().unwrap_or(id);
        let cesta = odkaz.split('?').next().unwrap_or(odkaz);
        let t = self.podla_s3(id)?;
        (t.s3_plagat.as_deref() == Some(cesta)).then(|| t.kluc_plagatu()).flatten()
    }

    /// Titul podľa IMDb.
    pub fn podla_imdb(&self, imdb: &str) -> Option<&Titul> {
        self.imdb.get(imdb).map(|&i| &self.tituly[i])
    }

    /// H64: výber plagátu a pôvodný jazyk titulu TMDB (`None` = register ho nepozná).
    pub fn plagat_tmdb(&self, serial: bool, id: u64) -> (Option<PlagatTitulu>, Option<String>) {
        match self.tmdb.get(&(serial, id)).map(|&i| &self.tituly[i]) {
            Some(t) => (t.plagat.clone(), t.jazyk.clone()),
            None => (None, None),
        }
    }

    /// H64: zapamätá výber plagátu (a pôvodný jazyk) titulu TMDB – nový záznam, ak ho register nemá. `true` = zmena.
    pub fn zapamataj_plagat(
        &mut self,
        serial: bool,
        id: u64,
        plagat: PlagatTitulu,
        jazyk: Option<String>,
        dnes: u64,
    ) -> bool {
        self.zapamataj(Titul {
            tmdb: Some((serial, id)),
            jazyk,
            plagat: Some(plagat),
            videne: dnes,
            ..Default::default()
        })
    }

    /// H64: zabudne výber plagátu titulu (súbor na serveri TMDB už nie je) – nabudúce sa spýta znova. `true` = zmena.
    pub fn zabudni_plagat(&mut self, serial: bool, id: u64) -> bool {
        match self.tmdb.get(&(serial, id)).copied() {
            Some(i) if self.tituly[i].plagat.is_some() => {
                self.tituly[i].plagat = None;
                self.zmeneny = true;
                true
            }
            _ => false,
        }
    }

    /// Zapamätá titul: zlúči sa so záznamom s rovnakým TMDB, IMDb alebo id v S3 (prázdne polia doplní, nové
    /// hodnoty prepíšu staré). Id v S3 patrí vždy len jednému titulu. Vráti `true`, ak sa niečo zmenilo.
    pub fn zapamataj(&mut self, t: Titul) -> bool {
        if t.tmdb.is_none() && t.imdb.is_none() {
            return false;
        }
        // zhoda podľa TMDB; podľa IMDb a id v S3 len bez rozporu (iné TMDB či IMDb = iný titul – id v S3 mu prejde)
        let bez_rozporu = |x: &Titul| {
            (t.tmdb.is_none() || x.tmdb.is_none() || x.tmdb == t.tmdb)
                && (t.imdb.is_none() || x.imdb.is_none() || x.imdb == t.imdb)
        };
        let i = t
            .tmdb
            .and_then(|k| self.tmdb.get(&k).copied())
            .or_else(|| {
                t.imdb
                    .as_ref()
                    .and_then(|k| self.imdb.get(k).copied())
                    .filter(|&i| bez_rozporu(&self.tituly[i]))
            })
            .or_else(|| {
                t.s3.as_ref().and_then(|k| self.s3.get(k).copied()).filter(|&i| bez_rozporu(&self.tituly[i]))
            });
        let Some(i) = i else {
            self.vloz(t);
            return true;
        };
        let stary = self.tituly[i].clone();
        let mut n = stary.clone();
        n.tmdb = t.tmdb.or(n.tmdb);
        n.imdb = t.imdb.or(n.imdb);
        n.s3_plagat = if t.s3.is_some() { t.s3_plagat } else { n.s3_plagat };
        n.s3 = t.s3.or(n.s3);
        n.sledovanie = t.sledovanie.or(n.sledovanie);
        if !t.nazov.is_empty() {
            n.nazov = t.nazov;
        }
        n.rok = t.rok.or(n.rok);
        n.jazyk = t.jazyk.or(n.jazyk);
        n.plagat = t.plagat.or(n.plagat);
        // deň použitia sa zapíše najviac raz za deň (bez zbytočného zápisu na kartu)
        n.videne = n.videne.max(t.videne);
        if n == stary {
            return false;
        }
        if let Some(x) = stary.s3.as_ref().filter(|x| n.s3.as_ref() != Some(*x))
            && self.s3.get(x) == Some(&i)
        {
            self.s3.remove(x);
        }
        self.nastav_indexy(i, &n);
        self.tituly[i] = n;
        self.zmeneny = true;
        true
    }

    fn vloz(&mut self, t: Titul) {
        if self.tituly.len() >= NAJVIAC_TITULOV
            && let Some(i) = self.tituly.iter().enumerate().min_by_key(|(_, t)| t.videne).map(|(i, _)| i)
        {
            self.tituly.swap_remove(i);
            self.preindexuj();
        }
        let i = self.tituly.len();
        self.tituly.push(Titul::default());
        self.nastav_indexy(i, &t);
        self.tituly[i] = t;
        self.zmeneny = true;
    }

    /// Indexy pre titul `i` s novými hodnotami; id v S3, ktoré mal iný titul, sa mu odoberie.
    fn nastav_indexy(&mut self, i: usize, t: &Titul) {
        if let Some(k) = t.tmdb {
            self.tmdb.insert(k, i);
        }
        if let Some(k) = &t.imdb {
            self.imdb.insert(k.clone(), i);
        }
        if let Some(k) = &t.s3
            && let Some(j) = self.s3.insert(k.clone(), i)
            && j != i
            && let Some(x) = self.tituly.get_mut(j)
        {
            x.s3 = None;
            x.s3_plagat = None;
        }
    }

    fn preindexuj(&mut self) {
        self.tmdb.clear();
        self.imdb.clear();
        self.s3.clear();
        let tituly = std::mem::take(&mut self.tituly);
        for (i, t) in tituly.iter().enumerate() {
            self.nastav_indexy(i, t);
        }
        self.tituly = tituly;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Register procesu (na karte)
// ---------------------------------------------------------------------------------------------------------------

/// Register procesu `klic --tv` a miesto na karte (`None` = len pamäť).
struct Spolocny {
    miesto: Option<Box<dyn MiestoS3 + Send>>,
    register: Option<Register>,
    /// H489: súbor na karte sa ešte nepodarilo prečítať – kedy skúsiť znova; dovtedy sa neprepíše
    neprecitany: Option<Instant>,
}

static SPOLOCNY: Mutex<Spolocny> = Mutex::new(Spolocny { miesto: None, register: None, neprecitany: None });

fn spolocny() -> std::sync::MutexGuard<'static, Spolocny> {
    SPOLOCNY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Priečinok registra na 2. oddiele karty (pripojí sa len na čas čítania a zápisu).
#[derive(Debug, Clone)]
pub struct MiestoRegistra(pub crate::s3::OddielKarty);

impl MiestoS3 for MiestoRegistra {
    fn otvor(&self) -> io::Result<crate::s3::Otvorene> {
        self.0.otvor_na_datovom(PRIECINOK)
    }
}

/// Nastaví miesto registra na karte (proces TV pri štarte – 2. oddiel `ORCHIDEA/REGISTER/`). Bez volania len pamäť.
pub fn nastav_miesto(miesto: Box<dyn MiestoS3 + Send>) {
    let mut s = spolocny();
    s.miesto = Some(miesto);
    (s.register, s.neprecitany) = (None, None);
}

/// Práca s registrom procesu (pri prvom použití sa načíta z karty – jedno pripojenie).
pub fn s_registrom<T>(f: impl FnOnce(&mut Register) -> T) -> T {
    f(spolocny().priprav(Instant::now()))
}

impl Spolocny {
    /// Register z karty. **H489:** karta zaneprázdnená alebo nečitateľná → zatiaľ register len v pamäti a ďalší pokus
    /// najskôr o [`ZNOVA_PO`]; potom platí súbor z karty (čo sa zatiaľ zapamätalo, zistí sa znova). Kým sa súbor
    /// neprečítal, [`Self::uloz`] ho neprepíše.
    fn priprav(&mut self, teraz: Instant) -> &mut Register {
        if self.register.is_none() || self.neprecitany.is_some_and(|t| teraz >= t) {
            self.neprecitany = None;
            match self.miesto.as_ref().map(|m| precitaj(m.as_ref())) {
                None => {}
                Some(Ok(r)) => self.register = Some(r),
                Some(Err(_)) => self.neprecitany = Some(teraz + ZNOVA_PO),
            }
        }
        self.register.get_or_insert_with(Register::default)
    }

    fn uloz(&mut self) -> io::Result<Option<usize>> {
        let Spolocny { miesto: Some(m), register: Some(r), neprecitany: None } = self else {
            return Ok(None);
        };
        if !r.zmeneny {
            return Ok(None);
        }
        let o = m.otvor()?;
        let novy = o.priecinok().join("TITULY.NEW");
        std::fs::write(&novy, r.text())?;
        std::fs::rename(&novy, o.priecinok().join(SUBOR))?;
        r.zmeneny = false;
        Ok(Some(r.pocet()))
    }
}

/// H489: po akom čase sa neprečítaný register skúsi znova.
const ZNOVA_PO: Duration = Duration::from_secs(60);

/// Register z karty; súbor nie je = prázdny.
fn precitaj(m: &dyn MiestoS3) -> io::Result<Register> {
    let o = m.otvor()?;
    match std::fs::read_to_string(o.priecinok().join(SUBOR)) {
        Ok(t) => Ok(Register::z_textu(&t)),
        // súbor nie je alebo je poškodený (nie UTF-8) – ako prázdny
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) => {
            Ok(Register::default())
        }
        Err(e) => Err(e),
    }
}

/// Uloží register na kartu, ak sa zmenil (nový súbor a premenovanie – prerušený zápis nechá starý). Vráti počet
/// titulov v uloženom registri (`Ok(None)` = nebolo treba alebo bez karty).
pub fn uloz() -> io::Result<Option<usize>> {
    spolocny().uloz()
}

/// Dnešný deň (dni od 1970) pre [`Titul::videne`].
pub fn dnes() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

/// Kľúč plagátu položky S3 – len keď register pozná jej titul **a** odkaz je ten spárovaný plagát (pozadie, záber
/// dielu ani fotka herca tej istej položky nie). `id` môže mať príponu obrazovky (`…#plagat`).
pub fn kluc_plagatu_s3(id: &str, odkaz: &str) -> Option<String> {
    s_registrom(|r| r.kluc_plagatu_s3(id, odkaz))
}

/// H64: výber plagátu titulu TMDB z registra procesu (a pôvodný jazyk titulu).
pub fn plagat_titulu(serial: bool, id: u64) -> (Option<PlagatTitulu>, Option<String>) {
    s_registrom(|r| r.plagat_tmdb(serial, id))
}

/// H64: zapamätá výber plagátu titulu v registri procesu (na kartu pri [`uloz`]).
pub fn zapamataj_plagat(serial: bool, id: u64, plagat: PlagatTitulu, jazyk: Option<String>) -> bool {
    s_registrom(|r| r.zapamataj_plagat(serial, id, plagat, jazyk, dnes()))
}

/// H64: zabudne výber plagátu titulu v registri procesu.
pub fn zabudni_plagat(serial: bool, id: u64) -> bool {
    s_registrom(|r| r.zabudni_plagat(serial, id))
}

/// Kľúč plagátu pre IMDb `tt…`: TMDB, ak ho register pozná (ten istý kľúč ako IPTV a Moje zoznamy), inak IMDb.
pub fn kluc_plagatu_imdb(imdb: &str) -> Option<String> {
    let z_registra = s_registrom(|r| r.podla_imdb(imdb).and_then(Titul::kluc_plagatu));
    z_registra.or_else(|| crate::plagaty::titul_imdb(imdb))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn film(tmdb: u64, imdb: Option<&str>, s3: Option<&str>) -> Titul {
        Titul {
            tmdb: Some((false, tmdb)),
            imdb: imdb.map(String::from),
            s3: s3.map(String::from),
            s3_plagat: s3.map(|s| format!("/api/v1/images/{s}/poster")),
            nazov: format!("Film {tmdb}"),
            rok: Some(1999),
            videne: 20_000,
            ..Default::default()
        }
    }

    /// **H489:** karta zaneprázdnená pri prvom použití – register na karte sa neprepíše prázdnym, po uvoľnení sa načíta.
    #[test]
    fn h489_register_na_karte_prezije_zaneprazdnenu_kartu() {
        let k = crate::karta_pripojenie::skusobne_jadro::Karta::nova("register");
        let novy = || Spolocny {
            miesto: Some(Box::new(MiestoRegistra(k.oddiely()))),
            register: None,
            neprecitany: None,
        };
        let t0 = Instant::now();
        let mut s = novy();
        assert!(s.priprav(t0).zapamataj(film(603, None, None)));
        assert_eq!(s.uloz().unwrap(), Some(1));
        // nový proces, karta je zaneprázdnená
        k.zaneprazdni(u32::MAX);
        let mut s = novy();
        assert!(s.priprav(t0).zapamataj(film(604, None, None)));
        k.uvolni();
        assert_eq!(s.uloz().unwrap(), None, "neprečítaný register sa neprepíše");
        assert!(s.priprav(t0 + ZNOVA_PO).zapamataj(film(605, None, None)));
        assert_eq!(s.uloz().unwrap(), Some(2), "603 z karty a 605");
    }

    #[test]
    fn jeden_zaznam_na_titul_a_zlucenie() {
        let mut r = Register::default();
        assert!(r.zapamataj(film(603, None, None)));
        // ten istý film s IMDb a id v S3 → ten istý záznam
        assert!(r.zapamataj(film(603, Some("tt0133093"), Some("m1"))));
        assert!(!r.zapamataj(film(603, Some("tt0133093"), Some("m1"))), "bez zmeny");
        assert_eq!(r.pocet(), 1);
        let t = r.podla_s3("m1").unwrap();
        assert_eq!((t.tmdb, t.imdb.as_deref()), (Some((false, 603)), Some("tt0133093")));
        assert_eq!(t.kluc_plagatu().as_deref(), Some("tmdb:film:603"));
        assert_eq!(r.podla_imdb("tt0133093").unwrap().s3.as_deref(), Some("m1"));
        // seriál s tým istým číslom TMDB je iný titul
        assert!(r.zapamataj(Titul { tmdb: Some((true, 603)), ..film(603, None, None) }));
        assert_eq!(r.pocet(), 2);
        // id v S3 prejde na iný titul (párovanie sa spresnilo) – starý ho stratí
        assert!(r.zapamataj(film(604, None, Some("m1"))));
        assert_eq!(r.podla_s3("m1").unwrap().tmdb, Some((false, 604)));
        assert_eq!(r.podla_imdb("tt0133093").unwrap().s3, None);
        // bez TMDB aj IMDb sa nič nezapíše
        assert!(!r.zapamataj(Titul { nazov: "x".into(), ..Default::default() }));
        // kľúč plagátu S3 len pre spárovaný obrázok plagátu (podpis sa nepočíta), nie pre pozadie tej istej položky
        assert_eq!(
            r.kluc_plagatu_s3("m1#plagat", "/api/v1/images/m1/poster?sig=abc").as_deref(),
            Some("tmdb:film:604")
        );
        assert_eq!(r.kluc_plagatu_s3("m1", "/api/v1/images/m1/backdrop?sig=abc"), None);
        assert_eq!(r.kluc_plagatu_s3("m9", "/api/v1/images/m9/poster"), None);
    }

    /// H64: výber plagátu a pôvodný jazyk – zápis, zlúčenie s párovaním, súbor verzie 2 a čítanie verzie 1.
    #[test]
    fn vyber_plagatu_v_registri_a_verzia_suboru() {
        let mut r = Register::default();
        assert_eq!(r.plagat_tmdb(false, 603), (None, None));
        let cs = PlagatTitulu::Vybrany { jazyk: "cs".into(), cesta: "/abc.jpg".into() };
        assert!(r.zapamataj_plagat(false, 603, cs.clone(), Some("en".into()), 20_400));
        assert!(!r.zapamataj_plagat(false, 603, cs.clone(), Some("en".into()), 20_400), "bez zmeny");
        // párovanie neskôr výber nezmaže
        assert!(r.zapamataj(film(603, Some("tt0133093"), Some("m1"))));
        assert_eq!(r.plagat_tmdb(false, 603), (Some(cs.clone()), Some("en".into())));
        assert_eq!(r.pocet(), 1);
        let ja = PlagatTitulu::Ziadny { den: 20_401 };
        r.zapamataj_plagat(true, 77, ja.clone(), Some("ja".into()), 20_401);
        let t = r.text();
        assert!(t.contains("\ten\tcs:/abc.jpg\tFilm 603\n") && t.contains("\tja\tziadny:20401\t"), "{t}");
        let r2 = Register::z_textu(&t);
        assert_eq!(r2.tituly, r.tituly);
        assert_eq!(r2.plagat_tmdb(true, 77), (Some(ja), Some("ja".into())));
        // zabudnúť (súbor TMDB už nie je)
        let mut r3 = Register::z_textu(&t);
        assert!(r3.zabudni_plagat(false, 603) && !r3.zabudni_plagat(false, 603));
        assert_eq!(r3.plagat_tmdb(false, 603).0, None);
        // súbor verzie 1 (pred H64) sa prečíta; zlé hodnoty nových stĺpcov sa vynechajú
        let v1 = format!("{HLAVICKA_1}\n# x\nfilm:603\ttt0133093\tm1\t/p\t-\t1999\t20000\tMatrix\n");
        let r4 = Register::z_textu(&v1);
        assert_eq!((r4.pocet(), r4.podla_s3("m1").map(|t| t.nazov.as_str())), (1, Some("Matrix")));
        let zle = format!("{HLAVICKA}\nfilm:5\t-\t-\t-\t-\t-\t1\tJAP\tcs:abc.jpg\tx\n");
        assert_eq!(Register::z_textu(&zle).plagat_tmdb(false, 5), (None, None));
        assert!(je_cesta_tmdb("/a-b_c.jpg") && !je_cesta_tmdb("/a/b.jpg") && !je_cesta_tmdb("/../x"));
    }

    #[test]
    fn subor_tam_a_spat_a_limit() {
        let mut r = Register::default();
        r.zapamataj(film(603, Some("tt0133093"), Some("m1")));
        r.zapamataj(Titul { nazov: "Názov\tso\nzlými znakmi".into(), ..film(1399, None, None) });
        r.zapamataj(Titul { tmdb: None, imdb: Some("tt0944947".into()), ..Default::default() });
        let t = r.text();
        assert!(t.starts_with("ORCHIDEA register titulov 2\n# tmdb\t"), "{t}");
        assert_eq!(t.lines().count(), 5);
        let r2 = Register::z_textu(&t);
        assert_eq!(
            r2.tituly,
            r.tituly
                .iter()
                .map(|x| {
                    let mut x = x.clone();
                    x.nazov = x.nazov.replace(['\t', '\n'], " ");
                    x
                })
                .collect::<Vec<_>>()
        );
        assert!(!r2.zmeneny);
        assert_eq!(r2.podla_imdb("tt0944947").unwrap().kluc_plagatu().as_deref(), Some("imdb:tt0944947"));
        // iná verzia alebo poškodené riadky
        assert_eq!(Register::z_textu("iný súbor\nfilm:1\t-").pocet(), 0);
        assert_eq!(
            Register::z_textu(&format!("{HLAVICKA}\nzlý riadok\nfilm:0\t-\t-\t-\t-\t-\t0\t-\t-\tx\n"))
                .pocet(),
            0
        );
        // limit: preč najdlhšie nevidený
        let mut r = Register::default();
        for i in 0..NAJVIAC_TITULOV as u64 {
            r.vloz(Titul { videne: 30_000 + i, ..film(i + 1, None, None) });
        }
        r.tituly[5].videne = 1;
        r.zapamataj(film(999_999, None, None));
        assert_eq!(r.pocet(), NAJVIAC_TITULOV);
        assert!(!r.tmdb.contains_key(&(false, 6)), "najdlhšie nevidený preč");
        assert!(r.tmdb.contains_key(&(false, 999_999)) && r.tmdb.contains_key(&(false, 7)));
    }
}
