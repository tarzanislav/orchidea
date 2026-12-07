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
//! - **Nikdy sa preň nič nepýta** – zapisuje sa len to, čo aplikácie aj tak dostali (žiadna požiadavka navyše).
//! - Najviac [`NAJVIAC_TITULOV`] záznamov; nad limit preč najdlhšie nevidené. Do záznamu (denníka) len počty.

use std::collections::HashMap;
use std::io;
use std::sync::Mutex;

use crate::s3::MiestoS3;

/// Priečinok registra v spoločnom priečinku 2. oddielu.
pub const PRIECINOK: &str = "ORCHIDEA/REGISTER";
/// Súbor registra.
const SUBOR: &str = "TITULY.TXT";
/// Prvý riadok súboru – verzia formátu.
const HLAVICKA: &str = "ORCHIDEA register titulov 1";
/// Popis stĺpcov (druhý riadok).
const STLPCE: &str = "# tmdb\timdb\ts3\ts3_plagat\tsledovanie\trok\tvidene\tnazov";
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
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p(tmdb.as_deref()),
            p(self.imdb.as_deref()),
            p(self.s3.as_deref()),
            p(self.s3_plagat.as_deref()),
            p(self.sledovanie.as_deref()),
            self.rok.map_or("-".into(), |r| r.to_string()),
            self.videne,
            p(Some(&self.nazov)),
        )
    }

    fn z_riadku(r: &str) -> Option<Titul> {
        let c: Vec<&str> = r.split('\t').collect();
        let [tmdb, imdb, s3, s3_plagat, sledovanie, rok, videne, nazov] = c.as_slice() else { return None };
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
        if riadky.next().map(str::trim) != Some(HLAVICKA) {
            return r;
        }
        for t in riadky.filter(|l| !l.starts_with('#')).filter_map(Titul::z_riadku).take(NAJVIAC_TITULOV) {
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
}

static SPOLOCNY: Mutex<Spolocny> = Mutex::new(Spolocny { miesto: None, register: None });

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
    s.register = None;
}

/// Práca s registrom procesu (pri prvom použití sa načíta z karty – jedno pripojenie).
pub fn s_registrom<T>(f: impl FnOnce(&mut Register) -> T) -> T {
    let mut s = spolocny();
    if s.register.is_none() {
        let r = s
            .miesto
            .as_ref()
            .and_then(|m| m.otvor().ok())
            .and_then(|o| std::fs::read_to_string(o.priecinok().join(SUBOR)).ok())
            .map_or_else(Register::default, |t| Register::z_textu(&t));
        s.register = Some(r);
    }
    f(s.register.get_or_insert_with(Register::default))
}

/// Uloží register na kartu, ak sa zmenil (nový súbor a premenovanie – prerušený zápis nechá starý). Vráti počet
/// titulov v uloženom registri (`Ok(None)` = nebolo treba alebo bez karty).
pub fn uloz() -> io::Result<Option<usize>> {
    let mut s = spolocny();
    let Spolocny { miesto: Some(m), register: Some(r) } = &mut *s else { return Ok(None) };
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

/// Dnešný deň (dni od 1970) pre [`Titul::videne`].
pub fn dnes() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400)
}

/// Kľúč plagátu položky S3 – len keď register pozná jej titul **a** odkaz je ten spárovaný plagát (pozadie, záber
/// dielu ani fotka herca tej istej položky nie). `id` môže mať príponu obrazovky (`…#plagat`).
pub fn kluc_plagatu_s3(id: &str, odkaz: &str) -> Option<String> {
    s_registrom(|r| r.kluc_plagatu_s3(id, odkaz))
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

    #[test]
    fn subor_tam_a_spat_a_limit() {
        let mut r = Register::default();
        r.zapamataj(film(603, Some("tt0133093"), Some("m1")));
        r.zapamataj(Titul { nazov: "Názov\tso\nzlými znakmi".into(), ..film(1399, None, None) });
        r.zapamataj(Titul { tmdb: None, imdb: Some("tt0944947".into()), ..Default::default() });
        let t = r.text();
        assert!(t.starts_with("ORCHIDEA register titulov 1\n# tmdb\t"), "{t}");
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
            Register::z_textu(&format!("{HLAVICKA}\nzlý riadok\nfilm:0\t-\t-\t-\t-\t-\t0\tx\n")).pocet(),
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
