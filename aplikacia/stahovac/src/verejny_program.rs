//! **Verejný program staníc** – aby bol v TV programe aspoň nejaký program, aj keď divák nemá IPTV (vlastník
//! 28. 12. 2026). Vyše 30 staníc má program na vlastnej verejnej stránke a čítať ho nezakazuje. Stránku stiahne tento
//! počítač, obsah z nej vyberú čitatelia prevzatí z projektu Večernica (`pc/rozhranie/src/vecernica`) a výsledok
//! ostane len tu. Adresy a pravidlá sú podľa Večernice (`06-aplikacie/pocitac/zdroj/src/most.rs`, ten istý autor).
//!
//! **Šetrne:** jedna požiadavka naraz a ten istý server najviac raz za [`ROZOSTUP_SERVERA`], dnešok a zajtrajšok raz
//! za deň, ďalšie dni raz za tri dni, starý deň iba raz, najviac [`STROP_DNA`] požiadaviek denne na stanicu. Keď sa
//! server neozve, má [`BEZ_SPOJENIA_S`] pokoj, keď odmietne, [`PO_ODMIETNUTI_S`]. Počítadlá prežijú reštart.

use crate::siet::SietOrchidea;
use orchidea_media::json::Json;
use orchidea_pomocky::datum;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const HODINA_S: i64 = 3600;
const DEN_S: i64 = 24 * HODINA_S;
const ROZOSTUP_SERVERA: Duration = Duration::from_millis(1500);
/// Stránka bez programu (iný deň, odmietnutá) sa skúsi znova až potom.
const PO_CHYBE_S: i64 = 3 * HODINA_S;
/// Pokoj celého servera.
const BEZ_SPOJENIA_S: i64 = 600;
const PO_ODMIETNUTI_S: i64 = HODINA_S;
const STROP_DNA: u32 = 45;
const NAJVIAC_BAJTOV: usize = 12 << 20;
/// Prečítané dni sa nechajú týždeň.
const DNI_ARCHIVU: i64 = 7;
const STAV: &str = "stav.txt";

/// Deň: poradové číslo od roku 1970 a zápis `RRRR-MM-DD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Den {
    pub cislo: i64,
    pub zapis: String,
}

impl Den {
    pub fn z_cisla(cislo: i64) -> Den {
        let (r, m, d) = datum::datum_z_dni(cislo);
        Den { cislo, zapis: format!("{r:04}-{m:02}-{d:02}") }
    }

    fn d(&self) -> &str {
        &self.zapis[8..]
    }

    fn m(&self) -> &str {
        &self.zapis[5..7]
    }

    fn r(&self) -> &str {
        &self.zapis[..4]
    }
}

struct Stranka {
    id: &'static str,
    server: &'static str,
    cesta: fn(&Den) -> String,
    /// všetky dni na jednej adrese
    naraz: bool,
    /// tento systém občas pošle iný deň, než o aký sa žiadalo – vtedy odpoveď neplatí
    over: bool,
    /// adresa dňa je iba v odkaze na hlavnej stránke programu
    odkazy: bool,
}

const fn denna(id: &'static str, server: &'static str, cesta: fn(&Den) -> String) -> Stranka {
    Stranka { id, server, cesta, naraz: false, over: false, odkazy: false }
}

const fn orf(id: &'static str, cesta: fn(&Den) -> String) -> Stranka {
    Stranka { odkazy: true, ..denna(id, "tv.orf.at", cesta) }
}

const STRANKY: [Stranka; 19] = [
    denna("stvr", "www.stvr.sk", |d| format!("/televizia/program?date={}", d.zapis)),
    denna("joj", "www.joj.sk", |d| {
        format!("/api/v1/program/details?channels=1,2,3,5,6,10,11,12,15,16,114,180&date={}", d.zapis)
    }),
    Stranka { naraz: true, ..denna("ta3", "www.ta3.com", |_| "/program".into()) },
    denna("lux", "www.tvlux.sk", |d| format!("/program/{}-{}-{}", d.d(), d.m(), d.r())),
    denna("ct", "www.ceskatelevize.cz", |d| format!("/tv-program/{}.{}.{}/", d.d(), d.m(), d.r())),
    Stranka { naraz: true, ..denna("barrandov", "barrandov.tv", |_| "/program/".into()) },
    denna("rebel", "tvrebel.cz", |d| format!("/program/?den={}", d.zapis)),
    denna("relax", "televizerelax.cz", |d| format!("/program/?den={}", d.zapis)),
    denna("noe", "www.tvnoe.cz", |d| format!("/program?d={}", d.zapis)),
    denna("filmeurope", "www.filmeurope.sk", |d| format!("/en/tv/?day={}", d.zapis)),
    Stranka {
        over: true,
        ..denna("filmplus", "filmplustv.cz", |d| format!("/pages/getEpgByDate?date={}&id=24", d.zapis))
    },
    Stranka {
        over: true,
        ..denna("minimax", "minimaxcz.tv", |d| format!("/pages/getEpgByDate?date={}&id=23", d.zapis))
    },
    Stranka {
        over: true,
        ..denna("jimjam", "pe.jimjam.tv", |d| format!("/pages/getEpgByDate?date={}&id=127", d.zapis))
    },
    denna("golf", "www.golfchannel.cz", |d| format!("/stranky/tv-program_40_stranka.html?day={}", d.zapis)),
    orf("orf1", |_| "/program/orf1/".into()),
    orf("orf2", |_| "/program/orf2/".into()),
    orf("orf3", |_| "/program/orf3/".into()),
    orf("orfs", |_| "/program/orfs/".into()),
    orf("kids", |_| "/program/kids/".into()),
];

/// Odkaz na žiadaný deň na hlavnej stránke a či je to deň, ktorý práve ukazuje.
fn odkaz_dna(stranka: &str, cesta: &str, den: &Den) -> Option<(String, bool)> {
    let zaciatok = format!("{cesta}index~_day-{}-{}-{}_-", den.d(), den.m(), den.r());
    let i = stranka.find(&zaciatok)?;
    let zvysok = &stranka[i + zaciatok.len()..];
    let n = zvysok.bytes().take(64).take_while(u8::is_ascii_hexdigit).count();
    if n == 0 || !zvysok[n..].starts_with(".html\"") {
        return None;
    }
    let polozka = stranka[..i].rfind("<li").map_or("", |z| &stranka[z..i]);
    Some((format!("{zaciatok}{}.html", &zvysok[..n]), polozka.contains("ds-selected")))
}

/// Čo čitateľ na stránke vie: koľko dní dopredu a či je tam aj včerajšok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rozsah {
    pub id: String,
    pub vpred: i64,
    pub vcera: bool,
}

/// Stiahnutie adresy: stav HTTP a text.
pub type Stiahni = Box<dyn FnMut(&str) -> Result<(u16, String), String> + Send>;

/// Skutočná sieť: HTTPS s overením servera, najviac tri presmerovania na to isté HTTPS.
pub fn zo_siete() -> Stiahni {
    let mut siet = SietOrchidea::nova();
    Box::new(move |adresa| {
        let mut url = orchidea_siet::http::Url::rozober(adresa).map_err(|_| "neplatná adresa".to_string())?;
        let polia = [("Accept", "text/html, application/json"), ("Accept-Language", "sk,cs;q=0.9")];
        for _ in 0..3 {
            let (stav, ciel, telo) = siet.ziskaj_stranku(&url, &polia, NAJVIAC_BAJTOV)?;
            match ciel.filter(|_| (300..400).contains(&stav)) {
                Some(c) => {
                    url = url.spoj(&c).map_err(|_| "neplatné presmerovanie".to_string())?;
                    if !url.zabezpecene {
                        return Err("presmerovanie bez HTTPS".into());
                    }
                }
                None => return Ok((stav, telo)),
            }
        }
        Err("priveľa presmerovaní".into())
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Pokus {
    kedy: i64,
    ok: bool,
}

#[derive(Default)]
struct Stav {
    zapnuty: bool,
    koniec: bool,
    rozsahy: Vec<Rozsah>,
    /// posledný pokus o stránku (`id`, deň; stránka so všetkými dňami má deň 0)
    pokusy: HashMap<(String, i64), Pokus>,
    /// požiadavky stránky v dni
    pocty: HashMap<String, (i64, u32)>,
    /// servery, ktoré majú do daného času pokoj
    pauzy: HashMap<&'static str, i64>,
}

impl Stav {
    fn text(&self) -> String {
        let mut t = String::from("# ORCHIDEA: kedy sa čítali verejné stránky staníc\n");
        let mut v: Vec<_> = self.pokusy.iter().collect();
        v.sort_by(|a, b| a.0.cmp(b.0));
        for ((id, den), p) in v {
            t.push_str(&format!("pokus\t{id}\t{den}\t{}\t{}\n", p.kedy, u8::from(p.ok)));
        }
        let mut v: Vec<_> = self.pocty.iter().collect();
        v.sort();
        for (id, (den, n)) in v {
            t.push_str(&format!("pocet\t{id}\t{den}\t{n}\n"));
        }
        t
    }

    fn nacitaj(&mut self, t: &str) {
        for r in t.lines() {
            let p: Vec<&str> = r.split('\t').collect();
            match p.as_slice() {
                ["pokus", id, den, kedy, ok] => {
                    if let (Ok(d), Ok(kedy)) = (den.parse(), kedy.parse()) {
                        self.pokusy.insert(((*id).into(), d), Pokus { kedy, ok: *ok == "1" });
                    }
                }
                ["pocet", id, den, n] => {
                    if let (Ok(d), Ok(n)) = (den.parse(), n.parse()) {
                        self.pocty.insert((*id).into(), (d, n));
                    }
                }
                _ => {}
            }
        }
    }

    fn treba(&self, s: &Stranka, den: i64, dnes: i64, teraz: i64) -> bool {
        let kluc = (s.id.to_string(), if s.naraz { 0 } else { den });
        let Some(p) = self.pokusy.get(&kluc) else { return true };
        let platnost = match den {
            _ if !p.ok => PO_CHYBE_S,
            _ if s.naraz => 20 * HODINA_S,
            d if d < dnes => i64::MAX / 2,
            d if d <= dnes + 1 => 20 * HODINA_S,
            _ => 3 * DEN_S,
        };
        teraz - p.kedy >= platnost
    }

    /// Čo stiahnuť teraz: najprv dnešok všetkých staníc, potom včerajšok a ďalšie dni.
    fn dalsia(&self, dnes: i64, teraz: i64) -> Option<(&'static Stranka, Den)> {
        if !self.zapnuty {
            return None;
        }
        let najdalej = self.rozsahy.iter().map(|r| r.vpred).max()?;
        for posun in [0, -1].into_iter().chain(1..=najdalej) {
            for r in &self.rozsahy {
                let Some(s) = STRANKY.iter().find(|s| s.id == r.id) else { continue };
                if self.pauzy.get(s.server).is_some_and(|p| *p > teraz) {
                    continue;
                }
                let v_rozsahu = posun <= r.vpred && (posun >= 0 || r.vcera) && (!s.naraz || posun == 0);
                let pod_stropom = self.pocty.get(s.id).is_none_or(|(d, n)| *d != dnes || *n < STROP_DNA);
                if v_rozsahu && pod_stropom && self.treba(s, dnes + posun, dnes, teraz) {
                    return Some((s, Den::z_cisla(dnes + posun)));
                }
            }
        }
        None
    }
}

struct Spolocne {
    stav: Mutex<Stav>,
    zmena: Condvar,
    priecinok: PathBuf,
}

impl Spolocne {
    fn stav(&self) -> MutexGuard<'_, Stav> {
        self.stav.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Sťahovanie stránok na pozadí a prečítané dni na disku.
pub struct VerejnyProgram(Arc<Spolocne>);

impl std::fmt::Debug for VerejnyProgram {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VerejnyProgram(zapnutý {})", self.0.stav().zapnuty)
    }
}

impl Drop for VerejnyProgram {
    fn drop(&mut self) {
        self.0.stav().koniec = true;
        self.0.zmena.notify_all();
    }
}

fn zapis(c: &Path, t: &str) -> std::io::Result<()> {
    let nove = c.with_extension("nove");
    std::fs::write(&nove, t)?;
    std::fs::rename(&nove, c)
}

impl VerejnyProgram {
    /// `pasmo_min` = posun miestneho času (dni sú miestne). Vypnutý, kým ho riadenie nezapne.
    pub fn spusti(
        pamat: &Path,
        pasmo_min: i32,
        stiahni: Stiahni,
        zobud: Arc<dyn Fn() + Send + Sync>,
    ) -> VerejnyProgram {
        let priecinok = pamat.join("stranky");
        let mut stav = Stav::default();
        stav.nacitaj(&std::fs::read_to_string(priecinok.join(STAV)).unwrap_or_default());
        let s = Arc::new(Spolocne { stav: Mutex::new(stav), zmena: Condvar::new(), priecinok });
        let v = s.clone();
        let _ = std::thread::Builder::new()
            .name("verejny-program".into())
            .spawn(move || slucka(&v, i64::from(pasmo_min) * 60, stiahni, &*zobud));
        VerejnyProgram(s)
    }

    pub fn zapni(&self, ano: bool) {
        let mut s = self.0.stav();
        if s.zapnuty != ano {
            s.zapnuty = ano;
            self.0.zmena.notify_all();
        }
    }

    /// Zatiaľ sa nepodarilo načítať nič (napríklad nie je internet).
    pub fn nejde(&self) -> bool {
        let s = self.0.stav();
        s.zapnuty && s.pauzy.len() >= 3 && !s.pokusy.values().any(|p| p.ok)
    }

    /// Čo vedia čitatelia v rozhraní; bez toho sa nesťahuje nič.
    pub fn nastav_rozsahy(&self, v: Vec<Rozsah>) {
        let mut s = self.0.stav();
        if s.rozsahy != v {
            s.rozsahy = v;
            self.0.zmena.notify_all();
        }
    }

    fn subor(&self, id: &str, den: &str, pripona: &str) -> Option<PathBuf> {
        let dobre = STRANKY.iter().any(|s| s.id == id)
            && den.len() == 10
            && den.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        dobre.then(|| self.0.priecinok.join(format!("{id}_{den}.{pripona}")))
    }

    /// Stiahnuté stránky, ktoré ešte čitateľ nečítal: (stránka, deň).
    pub fn cakaju(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = std::fs::read_dir(&self.0.priecinok)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let m = e.file_name().into_string().ok()?;
                let (id, den) = m.strip_suffix(".html")?.split_once('_')?;
                Some((id.to_string(), den.to_string()))
            })
            .collect();
        v.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        v
    }

    pub fn stranka(&self, id: &str, den: &str) -> Option<String> {
        std::fs::read_to_string(self.subor(id, den, "html")?).ok()
    }

    /// Čitateľ stránku prečítal; `dni` = `{"RRRR-MM-DD": [riadky programu]}`. Prázdny deň neprepíše dobrý.
    pub fn precitane(&self, id: &str, den: &str, dni: &Json) -> Result<(), String> {
        let html = self.subor(id, den, "html").ok_or("neznáma stránka")?;
        if let Json::Objekt(v) = dni {
            for (d, riadky) in v.iter().filter(|(_, r)| matches!(r, Json::Pole(p) if !p.is_empty())) {
                let c = self.subor(id, d, "json").ok_or("neplatný deň")?;
                zapis(&c, &riadky.zapis()).map_err(|e| format!("Program sa nepodarilo uložiť ({e})."))?;
            }
        }
        let _ = std::fs::remove_file(html);
        Ok(())
    }

    /// Všetky prečítané riadky ako jedno pole JSON; staršie než týždeň sa zmažú.
    pub fn riadky(&self, dnes: i64) -> String {
        let najstarsi = Den::z_cisla(dnes - DNI_ARCHIVU).zapis;
        let mut subory: Vec<_> =
            std::fs::read_dir(&self.0.priecinok).into_iter().flatten().flatten().map(|e| e.path()).collect();
        subory.sort();
        let mut v = Vec::new();
        for c in subory {
            let Some(meno) = c.file_name().and_then(|m| m.to_str()) else { continue };
            let Some((_, den)) = meno.strip_suffix(".json").and_then(|m| m.split_once('_')) else { continue };
            if den < najstarsi.as_str() {
                let _ = std::fs::remove_file(&c);
                continue;
            }
            // súbory zapisuje len `precitane`: neprázdne pole JSON
            let t = std::fs::read_to_string(&c).unwrap_or_default();
            if let Some(r) = t.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                v.push(r.to_string());
            }
        }
        format!("[{}]", v.join(","))
    }
}

/// Sťahuje podľa [`Stav::dalsia`], kým program beží.
struct Pracovnik<'a> {
    s: &'a Spolocne,
    pasmo_s: i64,
    stiahni: Stiahni,
    /// posledná požiadavka na server
    servery: HashMap<&'static str, Instant>,
    /// hlavná stránka programu s odkazmi na dni a kedy sa stiahla
    hlavne: HashMap<&'static str, (i64, String)>,
}

/// Prečo stránka nie je.
enum Nie {
    /// server sa neozval – skúsi sa hneď po jeho pokoji
    BezSpojenia,
    /// odpovedal, ale tento deň nemá alebo odmietol
    BezProgramu,
}

impl Pracovnik<'_> {
    fn nacitaj(&mut self, x: &Stranka, cesta: &str) -> Result<String, Nie> {
        if let Some(p) = self.servery.get(x.server) {
            std::thread::sleep(ROZOSTUP_SERVERA.saturating_sub(p.elapsed()));
        }
        let r = (self.stiahni)(&format!("https://{}{cesta}", x.server));
        self.servery.insert(x.server, Instant::now());
        let teraz = crate::system::teraz();
        let mut stav = self.s.stav();
        let Ok((kod, t)) = r else {
            stav.pauzy.insert(x.server, teraz + BEZ_SPOJENIA_S);
            return Err(Nie::BezSpojenia);
        };
        let dnes = (teraz + self.pasmo_s).div_euclid(DEN_S);
        let p = stav.pocty.entry(x.id.into()).or_default();
        *p = if p.0 == dnes { (dnes, p.1 + 1) } else { (dnes, 1) };
        if kod != 200 {
            stav.pauzy.insert(x.server, teraz + PO_ODMIETNUTI_S);
            return Err(Nie::BezProgramu);
        }
        Ok(t)
    }

    fn den(&mut self, x: &'static Stranka, den: &Den) -> Result<String, Nie> {
        let cesta = (x.cesta)(den);
        let t = if x.odkazy {
            let teraz = crate::system::teraz();
            let hlavna = match self.hlavne.get(x.id).filter(|(k, _)| teraz - k < 20 * HODINA_S) {
                Some((_, t)) => t.clone(),
                None => {
                    let t = self.nacitaj(x, &cesta)?;
                    self.hlavne.insert(x.id, (teraz, t.clone()));
                    t
                }
            };
            match odkaz_dna(&hlavna, &cesta, den).ok_or(Nie::BezProgramu)? {
                (_, true) => hlavna,
                (c, false) => self.nacitaj(x, &c)?,
            }
        } else {
            self.nacitaj(x, &cesta)?
        };
        let dobra = !x.over || t.contains(&format!("\"PROGRAM_DATETIME\":\"{}", den.zapis));
        dobra.then_some(t).ok_or(Nie::BezProgramu)
    }

    /// Čaká na prácu; `None` = koniec programu.
    fn dalsia(&self) -> Option<(&'static Stranka, Den)> {
        let mut stav = self.s.stav();
        loop {
            if stav.koniec {
                return None;
            }
            let teraz = crate::system::teraz();
            if let Some(x) = stav.dalsia((teraz + self.pasmo_s).div_euclid(DEN_S), teraz) {
                return Some(x);
            }
            let cakaj = Duration::from_secs(60);
            stav = self.s.zmena.wait_timeout(stav, cakaj).unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

fn slucka(s: &Spolocne, pasmo_s: i64, stiahni: Stiahni, zobud: &(dyn Fn() + Send + Sync)) {
    let mut p = Pracovnik { s, pasmo_s, stiahni, servery: HashMap::new(), hlavne: HashMap::new() };
    while let Some((x, den)) = p.dalsia() {
        let kedy = crate::system::teraz();
        let r = p.den(x, &den);
        let _ = std::fs::create_dir_all(&s.priecinok);
        let ok = match &r {
            Ok(t) => zapis(&s.priecinok.join(format!("{}_{}.html", x.id, den.zapis)), t).is_ok(),
            Err(_) => false,
        };
        let mut stav = s.stav();
        if !matches!(r, Err(Nie::BezSpojenia)) {
            stav.pokusy.insert((x.id.into(), if x.naraz { 0 } else { den.cislo }), Pokus { kedy, ok });
            stav.pokusy.retain(|(_, d), _| *d == 0 || *d >= den.cislo - 2 * DNI_ARCHIVU);
            let _ = zapis(&s.priecinok.join(STAV), &stav.text());
        }
        drop(stav);
        zobud();
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn rozsah(id: &str, vpred: i64, vcera: bool) -> Rozsah {
        Rozsah { id: id.into(), vpred, vcera }
    }

    #[test]
    fn adresy_dna() {
        let d = Den::z_cisla(datum::dni_z_datumu(2027, 1, 5));
        assert_eq!(d.zapis, "2027-01-05");
        let a = |id: &str| (STRANKY.iter().find(|s| s.id == id).unwrap().cesta)(&d);
        assert_eq!(a("ct"), "/tv-program/05.01.2027/");
        assert_eq!(a("lux"), "/program/05-01-2027");
        assert_eq!(a("golf"), "/stranky/tv-program_40_stranka.html?day=2027-01-05");
        let h = r#"<li class="ds-day ds-selected"><a href="/program/orf1/index~_day-05-01-2027_-ab12.html">x</a></li>
            <li class="ds-day"><a href="/program/orf1/index~_day-06-01-2027_-cd34.html">y</a></li>"#;
        let o = |c| odkaz_dna(h, "/program/orf1/", &Den::z_cisla(d.cislo + c));
        assert!(o(0).unwrap().1);
        assert_eq!(o(1).unwrap(), ("/program/orf1/index~_day-06-01-2027_-cd34.html".into(), false));
        assert_eq!(o(2), None);
    }

    #[test]
    fn poradie_a_platnost() {
        let mut s = Stav { zapnuty: true, ..Stav::default() };
        s.rozsahy = vec![rozsah("ct", 2, true), rozsah("ta3", 7, true), rozsah("rebel", 1, false)];
        let (dnes, t0) = (20_815, 20_815 * DEN_S + 1000);
        let mut poradie = Vec::new();
        while let Some((x, d)) = s.dalsia(dnes, t0) {
            poradie.push(format!("{}{:+}", x.id, d.cislo - dnes));
            let kluc = (x.id.to_string(), if x.naraz { 0 } else { d.cislo });
            s.pokusy.insert(kluc, Pokus { kedy: t0, ok: d.cislo != dnes + 2 });
        }
        assert_eq!(poradie, ["ct+0", "ta3+0", "rebel+0", "ct-1", "ct+1", "rebel+1", "ct+2"]);
        // neúspech má pokoj tri hodiny, dnešok a stránka so všetkými dňami platia 20 hodín
        let dalsia = |s: &Stav, t: i64| s.dalsia(dnes, t).map(|(x, d)| (x.id, d.cislo - dnes));
        assert_eq!(dalsia(&s, t0 + PO_CHYBE_S - 1), None);
        assert_eq!(dalsia(&s, t0 + PO_CHYBE_S), Some(("ct", 2)));
        assert_eq!(dalsia(&s, t0 + 20 * HODINA_S), Some(("ct", 0)));
        // zápis tam a späť, denný strop a vypnutie
        s.pocty.insert("ct".into(), (dnes, STROP_DNA));
        let mut z = Stav { zapnuty: true, rozsahy: s.rozsahy.clone(), ..Stav::default() };
        z.nacitaj(&s.text());
        assert_eq!((z.pokusy == s.pokusy, z.pocty == s.pocty), (true, true));
        assert_eq!(dalsia(&z, t0 + 20 * HODINA_S), Some(("ta3", 0)));
        z.pauzy.insert("www.ta3.com", t0 + 20 * HODINA_S + 1);
        assert_eq!(dalsia(&z, t0 + 20 * HODINA_S), Some(("rebel", 0)), "server má pokoj");
        z.zapnuty = false;
        assert_eq!(dalsia(&z, t0 + 20 * HODINA_S), None);
    }

    #[test]
    fn stiahnute_precitane_a_ulozene() {
        let d = std::env::temp_dir().join(format!("orchidea-verejny-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let adresy: Arc<Mutex<Vec<String>>> = Arc::default();
        let a = adresy.clone();
        let stiahni: Stiahni = Box::new(move |x| {
            a.lock().unwrap().push(x.into());
            Ok(if x.contains("tvrebel") { (503, String::new()) } else { (200, "<html>ok</html>".into()) })
        });
        let v = VerejnyProgram::spusti(&d, 60, stiahni, Arc::new(|| {}));
        v.nastav_rozsahy(vec![rozsah("ta3", 7, true), rozsah("rebel", 0, false)]);
        std::thread::sleep(Duration::from_millis(50));
        assert!(adresy.lock().unwrap().is_empty(), "vypnuté nič nesťahuje");
        v.zapni(true);
        let od = Instant::now();
        while adresy.lock().unwrap().len() < 2 || v.cakaju().is_empty() {
            assert!(od.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            *adresy.lock().unwrap(),
            ["https://www.ta3.com/program", "https://tvrebel.cz/program/?den="]
                .map(|x| if x.ends_with('=') { format!("{x}{}", v.cakaju()[0].1) } else { x.into() })
        );
        let (id, den) = v.cakaju().remove(0);
        assert_eq!((id.as_str(), v.stranka(&id, &den).unwrap().as_str()), ("ta3", "<html>ok</html>"));
        let dni = orchidea_media::json::rozober(
            format!(r#"{{"{den}":[{{"nazov":"Správy"}}],"2020-01-01":[1],"2027-01-01":[]}}"#).as_bytes(),
        );
        v.precitane(&id, &den, &dni.unwrap()).unwrap();
        assert!(v.cakaju().is_empty());
        let dnes = datum::dni_z_datumu(2026, 12, 28).max((crate::system::teraz() + 3600) / DEN_S);
        assert_eq!(v.riadky(dnes), r#"[{"nazov":"Správy"}]"#, "starý deň sa zmaže");
        assert!(v.stranka("../x", &den).is_none() && v.precitane("ct", "../../x.json", &Json::Null).is_err());
        drop(v);
        let _ = std::fs::remove_dir_all(&d);
    }
}
