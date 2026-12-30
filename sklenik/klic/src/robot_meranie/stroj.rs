//! **H462 – stroj robota na meranie** (čistá logika, čas v ms od štartu procesu, deň, minúta dňa a stav obrazovky
//! zvonku): rozvrh blokov, úkony a ich kroky (aj podľa stavu obrazovky Kinovne), film, pohotovosť, reštart,
//! ustúpenie pri zatvorenej bráne KLÍČA. Každé rozhodnutie je riadok `HYFA …`.

use super::obrazovka::Obrazovka;
use super::scenar::{Ciel, CielPanela, Dlzka, Krok, PlanFilmu, Podm, Ukon};
use super::{
    BLOK_NOC, BLOK_RESTART, BLOK_SKUSKA, BLOKY, DLZKA_BLOKU_MIN, DLZKA_SKUSKY_MIN, OKNO_ZACIATKU_MIN,
    RESTART_PO_BEHU_S,
};
use crate::hyfa::{Kluc, Signal, Stav, Vystup};
use std::collections::{BTreeMap, VecDeque};

/// Lehota na začiatok filmu (bez plánu servera / s plánom).
const FILM_ZACIATOK_MS: u64 = 20_000;
const FILM_PLAN_MS: u64 = 60_000;
/// Po Stop najviac toľko na koniec filmu.
const FILM_STOP_MS: u64 = 20_000;
/// Po konci epizódy toľko na ďalší diel.
const DALSI_DIEL_MS: u64 = 15_000;
/// Medzi úkonmi (ms).
const MEDZI_UKONMI: (u64, u64) = (60_000, 180_000);
/// Po núdzi strážcu tepla ešte toľko chladnutia.
const PO_NUDZI_MS: u64 = 10 * 60_000;
/// Riadok `HYFA stav robot_meranie` raz za toľko.
const STAV_KAZDYCH_MS: u64 = 30 * 60_000;
/// Krok podľa stavu obrazovky čaká na čerstvý stav najviac toľko.
const CERSTVY_STAV_MS: u64 = 6_000;
/// Reštart (blok 4:00) len v tomto okne (min) – neskoršie zapnutie krabičky ho nespustí.
const OKNO_RESTARTU_MIN: u32 = 10;

/// xorshift64* (Vigna 2016) – len časy pauz, nič tajné; semienko z dňa a bloku (každý deň rovnaký priebeh).
#[derive(Debug, Clone)]
struct Nahoda(u64);

impl Nahoda {
    fn medzi(&mut self, od: u64, do_: u64) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        od + x.wrapping_mul(0x2545_F491_4F6C_DD1D) % (do_.saturating_sub(od) + 1)
    }
}

/// Úkon sledovania počas filmu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pocas {
    Pauza,
    Pokracuj,
    Vpred,
    Vzad,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
enum FazaFilmu {
    Spusta {
        od: u64,
        plan: bool,
    },
    Hra {
        ukony: VecDeque<(u64, Pocas)>,
    },
    /// poslané Stop – čaká na koniec
    Konci {
        od: u64,
    },
    /// film skončil sám – o chvíľu sa ukáže, či nejde ďalší diel
    PoKonci {
        od: u64,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Film {
    plan: PlanFilmu,
    faza: FazaFilmu,
    od: u64,
    dalsi_diel: bool,
    t_max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
enum Cakanie {
    Do(u64),
    Na {
        ciel: Ciel,
        do_ms: u64,
        mozno: bool,
        lyra: bool,
    },
    Stav {
        podm: Podm,
        do_ms: u64,
    },
    Obraz {
        zapnuty: bool,
        do_ms: u64,
    },
    /// čerstvý stav obrazovky pre krok podľa stavu (krok je späť na začiatku radu)
    Cerstvy {
        do_ms: u64,
    },
    Restart {
        do_ms: u64,
    },
}

#[derive(Debug)]
struct Aktualny {
    meno: &'static str,
    kroky: VecDeque<Krok>,
    krok: usize,
    cakanie: Option<Cakanie>,
    film: Option<Film>,
    od: u64,
    /// riadky Domova od posledného klávesu (odpoveď môže prísť skôr, než robot začne čakať)
    nedavne: Vec<(String, Option<Signal>)>,
}

/// Súhrn bloku alebo dňa (úspešné, vynechané, dôvody).
#[derive(Debug, Default, Clone)]
struct Suhrn {
    ok: u32,
    vynechane: u32,
    filmov: u32,
    dovody: BTreeMap<String, u32>,
}

impl Suhrn {
    fn vynechaj(&mut self, dovod: &str) {
        self.vynechane += 1;
        *self.dovody.entry(dovod.to_string()).or_insert(0) += 1;
    }

    fn riadok(&self, den: i64, blok: &str, navyse: &str) -> String {
        let dovody: Vec<String> = self.dovody.iter().map(|(k, n)| format!("{k}:{n}")).collect();
        let datum = crate::s3_poziadavky_den::datum(den * 86_400);
        format!(
            "HYFA ROBOT_MERANIE den={} blok={blok} uspesnych={} vynechanych={} filmov={}{navyse} dovody={} (H462)",
            &datum[..10],
            self.ok,
            self.vynechane,
            self.filmov,
            if dovody.is_empty() { "-".into() } else { dovody.join(",") }
        )
    }
}

#[derive(Debug)]
struct Beh {
    blok: usize,
    den: i64,
    ukony: VecDeque<Ukon>,
    ukon: Option<Aktualny>,
    suhrn: Suhrn,
    od: u64,
    dalsi: u64,
    start_min: u32,
    dlzka_min: u32,
    po_brane_ms: u64,
}

/// Stroj robota.
#[derive(Debug)]
pub struct Stroj {
    rozvrh: [Option<u32>; 6],
    stav: Stav,
    nahoda: Nahoda,
    vystup: Vec<Vystup>,
    hotove: [Option<i64>; 7],
    /// krátka skúška namiesto rozvrhu (H488)
    skuska: bool,
    beh: Option<Beh>,
    posledny_stav: u64,
    obr: Option<Obrazovka>,
    obr_ms: u64,
    kluc_ms: u64,
    beh_s: Option<u64>,
    den: Option<(i64, Suhrn)>,
    /// prvok Domova, na ktorom kurzor naposledy stál
    zameranie: Option<String>,
}

fn hhmm(m: u32) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

/// Minúta `m` je v [od, od + dlzka) (aj cez polnoc).
fn v_okne(m: u32, od: u32, dlzka: u32) -> bool {
    (m + 1440 - od) % 1440 < dlzka
}

/// Kód dôvodu do denníka (len písmená, číslice a `_`).
fn kod(t: &str) -> String {
    let k: String = t.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    k.split('_').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("_")
}

fn plati(ciel: Ciel, r: &str, sig: Option<&Signal>) -> bool {
    match ciel {
        Ciel::ZameranieS3 => matches!(sig, Some(Signal::Zameranie(z)) if z.contains("MedialnyServer")),
        Ciel::S3Otvorene => sig == Some(&Signal::S3Otvorene),
        Ciel::S3Zatvorene => sig == Some(&Signal::S3Zatvorene),
        Ciel::Nahodne => r.contains("S3: náhodný výber – "),
    }
}

/// Podmienka na stav obrazovky.
fn splna(p: &Podm, o: &Obrazovka) -> bool {
    match p {
        Podm::Obrazovka(x) => o.obrazovka == *x,
        Podm::Zalozka(x) => o.zalozka == *x && matches!(o.obrazovka.as_str(), "kniznica" | "nahodny"),
        Podm::Mriezka => o.mriezka().is_some() && !o.menu && o.panel.is_none(),
        Podm::Panel(x) => o.panel.as_ref().is_some_and(|(d, _, _)| d.starts_with(x)),
        Podm::Polozky => o.poloziek > 0,
        Podm::Menu(b) => o.menu == *b,
        Podm::MenuIndex(i) => o.menu && o.menu_zamerana == Some(*i),
        Podm::Rad(i) => o.obrazovka == "domov" && o.rad == Some(*i),
        Podm::StlpecAspon(i) => o.stlpec.is_some_and(|s| s >= *i),
        Podm::MriezkaAspon(i) => o.mriezka().is_some_and(|m| m >= *i),
        Podm::PanelIndex(i) => o.panel.as_ref().is_some_and(|(_, z, _)| z == i),
    }
}

/// Klávesy na posun o `delta` (▲ záporné, ▼ kladné).
fn posun(delta: isize) -> Vec<Kluc> {
    let k = if delta < 0 { Kluc::Hore } else { Kluc::Dole };
    vec![k; delta.unsigned_abs()]
}

/// Výsledok kroku podľa stavu obrazovky.
enum Dyn {
    /// klávesy a potom overenie
    Klavesy(Vec<Kluc>, Podm),
    /// ďalšie kroky na začiatok
    Rozvin(Vec<Krok>),
    /// netreba nič (už je tam)
    Nic,
    Zlyhalo(&'static str),
}

impl Stroj {
    pub fn novy(rozvrh: [Option<u32>; 6]) -> Stroj {
        Stroj {
            rozvrh,
            stav: Stav::default(),
            nahoda: Nahoda(0x9E37_79B9_7F4A_7C15),
            vystup: vec![Vystup::Riadok(format!(
                "HYFA ROBOT_MERANIE start rozvrh={} (H462) – typický deň, požiadavky ako človek",
                rozvrh.iter().map(|m| m.map_or("-".into(), hhmm)).collect::<Vec<_>>().join(",")
            ))],
            hotove: [None; 7],
            skuska: false,
            beh: None,
            posledny_stav: 0,
            obr: None,
            obr_ms: 0,
            kluc_ms: 0,
            beh_s: None,
            den: None,
            zameranie: None,
        }
    }

    /// Hotové bloky (`den blok` po riadkoch) – na uloženie v `/run`.
    pub fn hotove_text(&self) -> String {
        self.hotove.iter().enumerate().filter_map(|(i, d)| d.map(|d| format!("{d} {i}\n"))).collect()
    }

    pub fn nacitaj_hotove(&mut self, t: &str) {
        for l in t.lines() {
            if let Some((d, i)) = l.split_once(' ')
                && let (Ok(d), Ok(i)) = (d.parse::<i64>(), i.parse::<usize>())
                && i < self.hotove.len()
            {
                self.hotove[i] = Some(d);
            }
        }
    }

    /// Ako dlho krabička beží (s) – reštart len po hodine behu, pohotovosť na noc len po reštarte.
    pub fn nastav_beh_s(&mut self, s: Option<u64>) {
        self.beh_s = s;
    }

    /// **H488:** krátka skúška – raz po štarte krabičky (hotové bloky v `/run`) namiesto rozvrhu dňa.
    pub fn nastav_skusku(&mut self, s: bool) {
        self.skuska = s;
    }

    /// Nový stav obrazovky Kinovne (proces TV).
    pub fn obrazovka(&mut self, t: &str, teraz: u64) {
        if let Some(o) = Obrazovka::z_textu(t) {
            self.obr = Some(o);
            self.obr_ms = teraz.max(self.kluc_ms);
        }
    }

    pub fn vezmi(&mut self) -> Vec<Vystup> {
        std::mem::take(&mut self.vystup)
    }

    fn kluc(&mut self, k: Kluc, teraz: u64) {
        self.kluc_ms = self.kluc_ms.max(teraz);
        // stav obrazovky pred týmto klávesom už neplatí
        if self.obr_ms >= self.kluc_ms {
            self.obr_ms = self.kluc_ms.saturating_sub(1);
        }
        self.vystup.push(Vystup::Kluc(k));
    }

    fn riadok(&mut self, r: String) {
        self.vystup.push(Vystup::Riadok(r));
    }

    fn t(&self) -> String {
        self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}"))
    }

    /// Čerstvý stav obrazovky (prišiel po poslednom klávese).
    fn cerstvy(&self) -> Option<&Obrazovka> {
        self.obr.as_ref().filter(|_| self.obr_ms >= self.kluc_ms && self.obr_ms > 0)
    }

    /// Riadok kroku úkonu.
    fn hlas(&mut self, vysledok: &str, navyse: &str) {
        let (blok, ukon, krok) = match &self.beh {
            Some(b) => (
                BLOKY[b.blok],
                b.ukon.as_ref().map_or("-", |u| u.meno),
                b.ukon.as_ref().map_or(0, |u| u.krok),
            ),
            None => ("-", "-", 0),
        };
        let n = if navyse.is_empty() { String::new() } else { format!(" {navyse}") };
        let t = self.t();
        self.riadok(format!(
            "HYFA scenar=typicky_den blok={blok} ukon={ukon} krok={krok} vysledok={vysledok}{n} t={t}"
        ));
    }

    /// Kedy treba ďalší krok (ms).
    pub fn termin(&self, teraz: u64) -> u64 {
        let za = |ms: u64| teraz + ms;
        let t = match self.beh.as_ref().and_then(|b| b.ukon.as_ref()) {
            Some(u) => match (&u.film, &u.cakanie) {
                (Some(f), _) => match &f.faza {
                    FazaFilmu::Hra { ukony } => ukony.front().map_or(za(30_000), |(t, _)| *t),
                    _ => za(1_000),
                },
                (None, Some(Cakanie::Do(t))) => *t,
                (None, Some(Cakanie::Restart { do_ms })) => *do_ms,
                (None, Some(_)) => za(300),
                (None, None) => za(200),
            },
            None => match &self.beh {
                Some(b) => b.dalsi.max(teraz).min(za(30_000)),
                None => za(30_000),
            },
        };
        t.max(teraz).min(self.posledny_stav + STAV_KAZDYCH_MS)
    }

    /// Riadok od KLÍČA (`STAV …` alebo `DOMOV <riadok Domova>`).
    pub fn vstup(&mut self, r: &str, teraz: u64) {
        if let Some(s) = Stav::z_riadku(r) {
            self.novy_stav(s, teraz);
        } else if let Some(d) = r.strip_prefix("DOMOV ") {
            self.domov(d, teraz);
        }
    }

    fn novy_stav(&mut self, s: Stav, teraz: u64) {
        let bola = self.stav.smie;
        self.stav = s;
        let teplota = self.stav.teplota;
        if let (Some(f), Some(t)) = (self.film_mut(), teplota) {
            f.t_max = Some(f.t_max.map_or(t, |m| m.max(t)));
        }
        if self.stav.smie {
            if !bola && let Some(b) = self.beh.as_mut() {
                b.dalsi = b.dalsi.max(teraz + b.po_brane_ms);
                b.po_brane_ms = 0;
            }
            return;
        }
        let dovod = self.stav.dovod.clone();
        if self.beh.as_ref().is_none_or(|b| b.ukon.is_none()) || dovod == "start" {
            return;
        }
        // brána sa zatvorila uprostred úkonu – úkon sa vynechá; svoj film robot zastaví (nie pri človeku)
        let vlastny_film = self.film_mut().is_some_and(|f| !matches!(f.faza, FazaFilmu::Konci { .. }));
        let zastavi = dovod != "clovek" && dovod != "domov";
        if let Some(f) = self.film_mut().cloned() {
            self.vysledok_filmu(&f, &format!("prerusene_{dovod}"), teraz);
        }
        self.hlas("prerusene", &format!("dovod={dovod}"));
        if zastavi && vlastny_film && self.stav.film {
            self.kluc(Kluc::Stop, teraz);
            self.kluc(Kluc::Domov, teraz);
        }
        if let Some(b) = self.beh.as_mut() {
            b.ukon = None;
            b.suhrn.vynechaj(&format!("prerusene_{}", kod(&dovod)));
            b.po_brane_ms = if dovod == "nudza" { PO_NUDZI_MS } else { 60_000 };
        }
    }

    fn film_mut(&mut self) -> Option<&mut Film> {
        self.beh.as_mut()?.ukon.as_mut()?.film.as_mut()
    }

    fn domov(&mut self, r: &str, teraz: u64) {
        let sig = crate::hyfa::signal(r);
        if let Some(Signal::Zameranie(z)) = &sig {
            self.zameranie = Some(z.clone());
        }
        let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) else { return };
        if u.film.is_some() {
            self.film_signal(sig, teraz);
            return;
        }
        let Some(Cakanie::Na { ciel, lyra, .. }) = u.cakanie.clone() else {
            if u.nedavne.len() < 64 {
                u.nedavne.push((r.to_string(), sig));
            }
            return;
        };
        if plati(ciel, r, sig.as_ref()) {
            u.cakanie = Some(Cakanie::Do(teraz + 500));
            return;
        }
        // poradie Domova LÝRA → Kinovňa (H242): Kinovňa je vpravo – raz
        if ciel == Ciel::ZameranieS3
            && !lyra
            && let Some(Signal::Zameranie(z)) = &sig
            && z.contains("Lyra")
        {
            if let Some(Cakanie::Na { lyra, .. }) = u.cakanie.as_mut() {
                *lyra = true;
            }
            self.kluc(Kluc::Vpravo, teraz);
            self.kluc(Kluc::Spat, teraz);
            return;
        }
        if let Some(Signal::Chyba { vypadok }) = sig {
            self.vynechaj(if vypadok { "s3_nedostupne" } else { "chyba_s3" }, teraz);
        }
    }

    fn film_signal(&mut self, sig: Option<Signal>, teraz: u64) {
        let Some(sig) = sig else { return };
        let Some(f) = self.film_mut() else { return };
        let mut stop = false;
        let mut koniec: Option<&'static str> = None;
        let mut vynechaj: Option<&'static str> = None;
        let mut oznacene = false;
        match (&f.faza, sig) {
            (FazaFilmu::Spusta { od, .. }, Signal::ZiadaPlan) => {
                f.faza = FazaFilmu::Spusta { od: *od, plan: true };
            }
            (FazaFilmu::Spusta { .. }, Signal::Prehrava(true)) => {
                f.od = teraz;
                f.faza = FazaFilmu::Hra { ukony: Self::rozvrh_filmu(&f.plan, teraz) };
            }
            (FazaFilmu::Spusta { .. }, Signal::Oznacene) => {
                oznacene = true;
                vynechaj = Some("titul_nedostupny");
            }
            (FazaFilmu::Spusta { .. }, Signal::Chyba { .. }) => vynechaj = Some("film_chyba"),
            (FazaFilmu::Hra { .. }, Signal::Prehrava(false)) => f.faza = FazaFilmu::PoKonci { od: teraz },
            (FazaFilmu::Konci { .. }, Signal::Prehrava(false)) => koniec = Some("ok"),
            (FazaFilmu::PoKonci { .. }, Signal::Prehrava(true)) => match f.plan.dalsi_diel_min {
                Some(m) if !f.dalsi_diel => {
                    f.dalsi_diel = true;
                    f.plan = PlanFilmu::kratko(m);
                    f.faza = FazaFilmu::Hra { ukony: Self::rozvrh_filmu(&f.plan, teraz) };
                }
                _ => {
                    stop = true;
                    f.faza = FazaFilmu::Konci { od: teraz };
                }
            },
            _ => {}
        }
        if stop {
            self.kluc(Kluc::Stop, teraz);
        }
        if oznacene {
            // OK trafilo Pozreté (titul nedostupný) – vrátiť tým istým tlačidlom
            self.kluc(Kluc::Ok, teraz);
        }
        if let Some(v) = koniec {
            self.koniec_filmu(v, teraz);
        }
        if let Some(d) = vynechaj {
            self.vynechaj(d, teraz);
        }
    }

    /// Plán úkonov počas filmu (časy v ms).
    fn rozvrh_filmu(p: &PlanFilmu, teraz: u64) -> VecDeque<(u64, Pocas)> {
        let min = |m: u64| teraz + m * 60_000;
        let (dlzka, najviac) = match p.dlzka {
            Dlzka::Min(m) => (u64::from(m), u64::from(m)),
            // posuny v prvej hodine filmu; Stop až po najdlhšom čase
            Dlzka::DoKonca(m) => (u64::from(m).min(60), u64::from(m)),
            // štvrtina sa rozloží pri spustení (Min)
            Dlzka::Stvrtina => (1, 1),
        };
        let mut u: Vec<(u64, Pocas)> = Vec::new();
        let pauza = u64::from(p.pauza_min.unwrap_or(0));
        if pauza > 0 {
            u.push((min(dlzka / 3 + 1), Pocas::Pauza));
            u.push((min(dlzka / 3 + 1 + pauza), Pocas::Pokracuj));
        }
        for i in 0..u64::from(p.posuny) {
            let kedy = dlzka * (i + 1) / (u64::from(p.posuny) + 1) + if i * 3 >= dlzka { pauza } else { 0 };
            u.push((min(kedy.max(1)) + 7_000 * i, if i % 2 == 0 { Pocas::Vpred } else { Pocas::Vzad }));
        }
        u.push((min(najviac + pauza), Pocas::Stop));
        u.sort_by_key(|(t, _)| *t);
        u.into()
    }

    fn vysledok_filmu(&mut self, f: &Film, vysledok: &str, teraz: u64) {
        let meno = self.beh.as_ref().and_then(|b| b.ukon.as_ref()).map_or("-", |u| u.meno);
        let min = teraz.saturating_sub(f.od) as f64 / 60_000.0;
        let t = f.t_max.map_or("-".into(), |t| format!("{t:.1}"));
        self.riadok(format!("HYFA film vysledok={vysledok} volba={meno} min={min:.1} t_max={t} (H462)"));
    }

    fn koniec_filmu(&mut self, vysledok: &str, teraz: u64) {
        let Some(f) = self.film_mut().cloned() else { return };
        self.vysledok_filmu(&f, vysledok, teraz);
        if let Some(b) = self.beh.as_mut() {
            b.suhrn.filmov += 1;
            if let Some(u) = b.ukon.as_mut() {
                u.film = None;
                u.cakanie = Some(Cakanie::Do(teraz + 3_000));
            }
        }
    }

    /// Úkon sa vynechá (bez opakovania): zapíše sa, svoj film zastaví, Kinovňu zatvorí, ďalší úkon o chvíľu.
    fn vynechaj(&mut self, dovod: &str, teraz: u64) {
        let film = self.film_mut().cloned();
        if let Some(f) = &film {
            self.vysledok_filmu(f, &format!("vynechane_{dovod}"), teraz);
        }
        let dovod = kod(dovod);
        self.hlas("vynechane", &format!("dovod={dovod}"));
        if film.is_some() && self.stav.film {
            self.kluc(Kluc::Stop, teraz);
        }
        // pohotovosť a prebudenie bez klávesu Domov (nič neotvorené)
        let meno = self.beh.as_ref().and_then(|b| b.ukon.as_ref()).map_or("-", |u| u.meno);
        if !matches!(meno, "prebud" | "restart") {
            self.kluc(Kluc::Domov, teraz);
        }
        let pauza = self.nahoda.medzi(60_000, 120_000);
        if let Some(b) = self.beh.as_mut() {
            b.ukon = None;
            b.suhrn.vynechaj(&format!("{meno}_{dovod}"));
            b.dalsi = teraz + pauza;
        }
    }

    /// Krok podľa času; `den` = miestny deň (dni od 1970), `None` bez času zo siete.
    pub fn tik(&mut self, teraz: u64, den: Option<i64>) {
        if self.posledny_stav == 0 || teraz >= self.posledny_stav + STAV_KAZDYCH_MS {
            self.posledny_stav = teraz.max(1);
            let blok = self.beh.as_ref().map_or("-", |b| BLOKY[b.blok]);
            let t = self.t();
            self.riadok(format!("HYFA stav robot_meranie blok={blok} t={t}"));
        }
        if self.beh.is_none() {
            self.mozno_zacni_blok(teraz, den);
            return;
        }
        if !self.stav.smie {
            return;
        }
        if self.beh.as_ref().is_some_and(|b| b.ukon.is_none()) {
            self.dalsi_ukon(teraz);
        } else {
            self.krok_ukonu(teraz);
        }
    }

    fn mozno_zacni_blok(&mut self, teraz: u64, den: Option<i64>) {
        let (Some(m), Some(den)) = (self.stav.minuta_dna, den) else { return };
        if !self.stav.smie || self.stav.film {
            return;
        }
        if self.skuska && self.hotove[BLOK_SKUSKA].is_none() {
            self.hotove[BLOK_SKUSKA] = Some(den);
            self.zacni_blok(BLOK_SKUSKA, den, m, DLZKA_SKUSKY_MIN, teraz);
            return;
        }
        let okno = |i: usize| if i == BLOK_RESTART { OKNO_RESTARTU_MIN } else { OKNO_ZACIATKU_MIN };
        let Some(i) = (0..self.rozvrh.len())
            .find(|&i| self.hotove[i] != Some(den) && self.rozvrh[i].is_some_and(|s| v_okne(m, s, okno(i))))
        else {
            return;
        };
        self.hotove[i] = Some(den);
        // reštart len po hodine behu (po reštarte sa nezopakuje); pohotovosť na noc len po reštarte
        let beh = self.beh_s.unwrap_or(0);
        if (i == BLOK_RESTART && beh < RESTART_PO_BEHU_S) || (i == BLOK_NOC && beh >= RESTART_PO_BEHU_S) {
            if i == BLOK_RESTART {
                self.riadok(format!("HYFA ROBOT_MERANIE blok=restart vynechany beh_s={beh} (H462)"));
            }
            return;
        }
        let start = self.rozvrh[i].unwrap_or(m);
        // koniec: najdlhšie trvanie, najneskôr začiatok ďalšieho bloku
        let dlzka = (0..self.rozvrh.len())
            .filter(|&j| j != i)
            .filter_map(|j| self.rozvrh[j].map(|s| (s + 1440 - start) % 1440))
            .filter(|&d| d > 0)
            .fold(DLZKA_BLOKU_MIN[i], u32::min);
        self.zacni_blok(i, den, start, dlzka, teraz);
    }

    fn zacni_blok(&mut self, i: usize, den: i64, start: u32, dlzka: u32, teraz: u64) {
        self.nahoda = Nahoda((den as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64 + 1) | 1);
        let ukony: VecDeque<Ukon> = super::scenar::ukony(i, den).into();
        self.riadok(format!(
            "HYFA ROBOT_MERANIE blok={} zaciatok ukonov={} do={} (H462)",
            BLOKY[i],
            ukony.len(),
            hhmm(start + dlzka)
        ));
        self.beh = Some(Beh {
            blok: i,
            den,
            ukony,
            ukon: None,
            suhrn: Suhrn::default(),
            od: teraz,
            dalsi: teraz,
            start_min: start,
            dlzka_min: dlzka,
            po_brane_ms: 0,
        });
    }

    fn koniec_bloku(&mut self, teraz: u64) {
        let Some(b) = self.beh.take() else { return };
        let min = teraz.saturating_sub(b.od) / 60_000;
        self.riadok(b.suhrn.riadok(b.den, BLOKY[b.blok], &format!(" min={min}")));
        // súhrn dňa (bloky domácnosti) – po večernom bloku
        let den = match self.den.take() {
            Some((d, s)) if d == b.den => (d, s),
            _ => (b.den, Suhrn::default()),
        };
        let mut s = den.1;
        if b.blok < BLOK_RESTART {
            s.ok += b.suhrn.ok;
            s.vynechane += b.suhrn.vynechane;
            s.filmov += b.suhrn.filmov;
            for (k, n) in b.suhrn.dovody {
                *s.dovody.entry(k).or_insert(0) += n;
            }
        }
        if b.blok == 3 {
            self.riadok(s.riadok(den.0, "den", ""));
        }
        self.den = Some((den.0, s));
    }

    fn dalsi_ukon(&mut self, teraz: u64) {
        let Some(b) = self.beh.as_mut() else { return };
        if teraz < b.dalsi {
            return;
        }
        let po_konci = self.stav.minuta_dna.is_some_and(|m| !v_okne(m, b.start_min, b.dlzka_min));
        if po_konci || b.ukony.is_empty() {
            // pohotovosť na konci bloku ide vždy (aj po čase) – ostatné úkony po čase vynechané
            let zvysne: Vec<Ukon> = b.ukony.drain(..).collect();
            let mut pohotovost = None;
            let film = self.stav.film;
            for u in zvysne {
                if u.meno == "pohotovost" && !film {
                    pohotovost = Some(u);
                    continue;
                }
                self.riadok(format!(
                    "HYFA scenar=typicky_den ukon={} vysledok=vynechane dovod=koniec_bloku",
                    u.meno
                ));
                if let Some(b) = self.beh.as_mut() {
                    b.suhrn.vynechaj("koniec_bloku");
                }
            }
            if let (Some(p), Some(b)) = (pohotovost, self.beh.as_mut()) {
                b.ukony.push_back(p);
                b.start_min = (b.start_min + 1440 - 1) % 1440;
                b.dlzka_min = 1441;
                return;
            }
            self.koniec_bloku(teraz);
            return;
        }
        // film človeka (bez klávesu po 30 min) – robot ho nezastaví, počká; po konci bloku pohotovosť nie
        if self.stav.film {
            if b.dlzka_min > 1440 {
                b.ukony.clear();
                b.suhrn.vynechaj("film_cloveka");
                self.riadok(
                    "HYFA scenar=typicky_den ukon=pohotovost vysledok=vynechane dovod=film_cloveka".into(),
                );
                self.koniec_bloku(teraz);
                return;
            }
            b.dalsi = teraz + 60_000;
            return;
        }
        let Some(u) = b.ukony.pop_front() else { return };
        b.ukon = Some(Aktualny {
            meno: u.meno,
            kroky: u.kroky.into(),
            krok: 0,
            cakanie: None,
            film: None,
            od: teraz,
            nedavne: Vec::new(),
        });
        self.hlas("zaciatok", "");
    }

    /// Krok podľa stavu obrazovky (menu, rad, mriežka, panel) – `None` = čaká na čerstvý stav.
    fn dynamicky(&mut self, k: &Krok) -> Option<Dyn> {
        let o = self.cerstvy()?.clone();
        Some(match k {
            Krok::OtvorMenu if o.menu => Dyn::Nic,
            Krok::OtvorMenu => {
                let n = match o.obrazovka.as_str() {
                    "domov" => o.stlpec.unwrap_or(0) + 1,
                    "kniznica" | "nahodny" if o.panel.is_none() => {
                        let mut c = o.zona.split(':').skip(1).filter_map(|x| x.parse::<usize>().ok());
                        match o.zona.split(':').next() {
                            Some("mriezka") => c.next().unwrap_or(0) % o.stlpcov.max(1) + 1,
                            Some("hlavicka") => c.next().unwrap_or(0) + 1,
                            Some("klavesnica") => 12,
                            _ => return Some(Dyn::Zlyhalo("menu_nejde")),
                        }
                    }
                    _ => return Some(Dyn::Zlyhalo("menu_nejde")),
                };
                Dyn::Klavesy(vec![Kluc::Vlavo; n], Podm::Menu(true))
            }
            Krok::MenuNa(mena) => {
                let (true, Some(z)) = (o.menu, o.menu_zamerana) else {
                    return Some(Dyn::Zlyhalo("menu_zatvorene"));
                };
                let Some(i) = o.polozka_menu(mena) else {
                    return Some(Dyn::Zlyhalo("polozka_menu_nenajdena"));
                };
                if i == z {
                    return Some(Dyn::Nic);
                }
                Dyn::Klavesy(posun(i as isize - z as isize), Podm::MenuIndex(i))
            }
            Krok::RadNa(idy) => {
                if o.obrazovka != "domov" {
                    return Some(Dyn::Zlyhalo("nie_domov_kinovne"));
                }
                if o.menu {
                    // po otvorení Kinovne je zameranie v ľavom menu (H224) – najprv ▶ do obsahu
                    return Some(Dyn::Rozvin(vec![
                        Krok::Klavesy(vec![Kluc::Vpravo]),
                        Krok::Stav(Podm::Menu(false), 6_000),
                        Krok::Pauza(1_000, 2_000),
                        Krok::RadNa(idy),
                    ]));
                }
                let Some(i) = o.rady.iter().position(|r| idy.contains(&r.as_str())) else {
                    return Some(Dyn::Zlyhalo("rad_nenajdeny"));
                };
                let z = o.rad.unwrap_or(0);
                if i == z {
                    return Some(Dyn::Nic);
                }
                Dyn::Klavesy(posun(i as isize - z as isize), Podm::Rad(i))
            }
            Krok::ZaViditelne => {
                let s = o.stlpec.unwrap_or(0);
                if o.viditelnych == 0 || o.v_rade <= o.viditelnych {
                    return Some(Dyn::Zlyhalo("rad_bez_skrytych"));
                }
                let n = o.viditelnych.saturating_sub(s).max(1);
                let mut v: Vec<Krok> = (0..n)
                    .flat_map(|_| [Krok::Klavesy(vec![Kluc::Vpravo]), Krok::Pauza(1_000, 2_500)])
                    .collect();
                v.push(Krok::Stav(Podm::StlpecAspon(o.viditelnych), 6_000));
                Dyn::Rozvin(v)
            }
            Krok::DruhaObrazovka => {
                let Some(i) = o.mriezka() else { return Some(Dyn::Zlyhalo("nie_mriezka")) };
                let (st, r) = (o.stlpcov.max(1), o.radov.max(1));
                let posledny_rad = o.poloziek.saturating_sub(1) / st * st;
                let ciel = (i + st * r).min(posledny_rad + i % st);
                if ciel < i + st {
                    return Some(Dyn::Zlyhalo("jedna_obrazovka"));
                }
                let mut v: Vec<Krok> = (0..r)
                    .flat_map(|_| [Krok::Klavesy(vec![Kluc::Dole]), Krok::Pauza(1_500, 3_000)])
                    .collect();
                v.push(Krok::Stav(Podm::MriezkaAspon(i + st), 6_000));
                Dyn::Rozvin(v)
            }
            Krok::DoMriezky => {
                if o.menu {
                    return Some(Dyn::Rozvin(vec![
                        Krok::Klavesy(vec![Kluc::Vpravo]),
                        Krok::Stav(Podm::Menu(false), 6_000),
                        Krok::Pauza(1_000, 2_000),
                        Krok::DoMriezky,
                    ]));
                }
                if o.poloziek == 0 {
                    return Some(Dyn::Zlyhalo("bez_poloziek"));
                }
                match o.zona.split(':').next() {
                    Some("mriezka") => Dyn::Nic,
                    Some("hlavicka") if !o.klavesnica => Dyn::Klavesy(vec![Kluc::Dole], Podm::Mriezka),
                    Some("hlavicka") => {
                        let mut v = vec![Kluc::Dole];
                        v.extend([Kluc::Vpravo; 12]);
                        Dyn::Klavesy(v, Podm::Mriezka)
                    }
                    Some("klavesnica") => Dyn::Klavesy(vec![Kluc::Vpravo; 12], Podm::Mriezka),
                    _ => Dyn::Zlyhalo("mriezka_nejde"),
                }
            }
            Krok::PanelNa(c) => {
                let Some((_, z, n)) = o.panel.clone() else { return Some(Dyn::Zlyhalo("panel_zatvoreny")) };
                let i = match *c {
                    CielPanela::Riadok(i) if i < n => i,
                    CielPanela::Riadok(_) => return Some(Dyn::Zlyhalo("panel_kratky")),
                    CielPanela::Posledny => n.saturating_sub(1),
                    CielPanela::Moznost(s) if n > 1 => 1 + s % (n - 1),
                    CielPanela::Moznost(_) => return Some(Dyn::Zlyhalo("bez_moznosti")),
                };
                if i == z {
                    return Some(Dyn::Nic);
                }
                Dyn::Klavesy(posun(i as isize - z as isize), Podm::PanelIndex(i))
            }
            _ => Dyn::Nic,
        })
    }

    fn krok_ukonu(&mut self, teraz: u64) {
        if self.film_mut().is_some() {
            self.krok_filmu(teraz);
            return;
        }
        let obraz = self.stav.obraz;
        let cerstvy = self.cerstvy().cloned();
        let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) else { return };
        match &u.cakanie {
            Some(Cakanie::Do(t)) if teraz < *t => return,
            Some(Cakanie::Na { do_ms, .. }) if teraz < *do_ms => return,
            Some(Cakanie::Na { ciel, mozno: false, .. }) => {
                let mut c = format!("bez_odozvy_{ciel:?}");
                if *ciel == Ciel::ZameranieS3 {
                    // kde kurzor stál, inak sa z čiernej skrinky nedá zistiť, čo robotovi vadilo
                    c += &match &self.zameranie {
                        Some(z) => format!("_na_{z}"),
                        None => "_bez_riadku".into(),
                    };
                }
                self.vynechaj(&c, teraz);
                return;
            }
            Some(Cakanie::Stav { podm, do_ms }) => {
                if cerstvy.as_ref().is_some_and(|o| splna(podm, o)) {
                    // stav sedí – ďalej
                } else if teraz < *do_ms {
                    return;
                } else {
                    let c = format!("stav_{podm:?}");
                    self.vynechaj(&c, teraz);
                    return;
                }
            }
            Some(Cakanie::Obraz { zapnuty, do_ms }) => {
                if obraz != *zapnuty {
                    if teraz < *do_ms {
                        return;
                    }
                    let c = if *zapnuty { "obraz_nezapol" } else { "pohotovost_nezacala" };
                    self.vynechaj(c, teraz);
                    return;
                }
            }
            Some(Cakanie::Cerstvy { do_ms }) => {
                if cerstvy.is_none() && teraz < *do_ms {
                    return;
                }
                if cerstvy.is_none() {
                    self.vynechaj("bez_stavu_obrazovky", teraz);
                    return;
                }
            }
            Some(Cakanie::Restart { do_ms }) => {
                if teraz < *do_ms {
                    return;
                }
                self.vynechaj("restart_nezacal", teraz);
                return;
            }
            _ => {}
        }
        let cakal_cerstvy = matches!(u.cakanie, Some(Cakanie::Cerstvy { .. }));
        u.cakanie = None;
        let Some(k) = u.kroky.pop_front() else {
            let min = teraz.saturating_sub(u.od) / 60_000;
            self.hlas("ok", &format!("min={min}"));
            let pauza = self.nahoda.medzi(MEDZI_UKONMI.0, MEDZI_UKONMI.1);
            if let Some(b) = self.beh.as_mut() {
                b.suhrn.ok += 1;
                b.ukon = None;
                b.dalsi = teraz + pauza;
            }
            return;
        };
        if !cakal_cerstvy {
            u.krok += 1;
        }
        let nedavne_plati = |c: &Ciel, u: &Aktualny| u.nedavne.iter().any(|(r, s)| plati(*c, r, s.as_ref()));
        let cakanie = match k {
            Krok::Klavesy(v) => {
                u.nedavne.clear();
                for kl in v {
                    self.kluc(kl, teraz);
                }
                Cakanie::Do(teraz + self.nahoda.medzi(1_000, 3_000))
            }
            Krok::Pauza(od, do_) => Cakanie::Do(teraz + self.nahoda.medzi(od, do_)),
            // odpoveď už prišla počas pauzy po klávese
            Krok::Cakaj(ciel, _) | Krok::Mozno(ciel, _) if nedavne_plati(&ciel, u) => {
                u.nedavne.clear();
                Cakanie::Do(teraz + 500)
            }
            Krok::Cakaj(ciel, l) => Cakanie::Na { ciel, do_ms: teraz + l, mozno: false, lyra: false },
            Krok::Mozno(ciel, l) => Cakanie::Na { ciel, do_ms: teraz + l, mozno: true, lyra: false },
            Krok::Stav(podm, l) => Cakanie::Stav { podm, do_ms: teraz + l },
            Krok::Obraz(zapnuty, l) => Cakanie::Obraz { zapnuty, do_ms: teraz + l },
            Krok::Restart(l) => Cakanie::Restart { do_ms: teraz + l },
            Krok::Zobud if !obraz => {
                self.kluc(Kluc::Spat, teraz);
                Cakanie::Do(teraz + 5_000)
            }
            Krok::Zobud => Cakanie::Do(teraz),
            Krok::Film(plan) => {
                self.zacni_film(plan, cerstvy.as_ref(), teraz);
                return;
            }
            k => match self.dynamicky(&k) {
                None => {
                    // čerstvý stav ešte neprišiel – krok späť a čakať
                    if let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) {
                        u.kroky.push_front(k);
                        u.cakanie = Some(Cakanie::Cerstvy {
                            do_ms: if cakal_cerstvy { teraz } else { teraz + CERSTVY_STAV_MS },
                        });
                    }
                    return;
                }
                Some(Dyn::Nic) => Cakanie::Do(teraz + 300),
                Some(Dyn::Zlyhalo(d)) => {
                    self.vynechaj(d, teraz);
                    return;
                }
                Some(Dyn::Klavesy(v, overenie)) => {
                    for kl in v {
                        self.kluc(kl, teraz);
                    }
                    Cakanie::Stav { podm: overenie, do_ms: teraz + 6_000 }
                }
                Some(Dyn::Rozvin(v)) => {
                    if let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) {
                        for k in v.into_iter().rev() {
                            u.kroky.push_front(k);
                        }
                    }
                    Cakanie::Do(teraz)
                }
            },
        };
        if let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) {
            u.cakanie = Some(cakanie);
        }
    }

    /// OK na Prehrať; štvrtina z dĺžky v detaile (bez nej sa úkon vynechá).
    fn zacni_film(&mut self, mut plan: PlanFilmu, o: Option<&Obrazovka>, teraz: u64) {
        if plan.dlzka == Dlzka::Stvrtina {
            match o.filter(|o| o.obrazovka == "detail").and_then(|o| o.detail_min) {
                Some(m) => plan.dlzka = Dlzka::Min((m / 4).max(1)),
                None => {
                    self.vynechaj("dlzka_neznama", teraz);
                    return;
                }
            }
        }
        self.kluc(Kluc::Ok, teraz);
        let plan_min = match plan.dlzka {
            Dlzka::Min(m) => m.to_string(),
            _ => "do_konca".into(),
        };
        let meno = self.beh.as_ref().and_then(|b| b.ukon.as_ref()).map_or("-", |u| u.meno);
        self.riadok(format!("HYFA film zaciatok volba={meno} plan_min={plan_min} (H462)"));
        let f = Film {
            plan,
            faza: FazaFilmu::Spusta { od: teraz, plan: false },
            od: teraz,
            dalsi_diel: false,
            t_max: self.stav.teplota,
        };
        if let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) {
            u.film = Some(f);
        }
    }

    fn krok_filmu(&mut self, teraz: u64) {
        let Some(f) = self.film_mut() else { return };
        let mut klavesy: Vec<Kluc> = Vec::new();
        let mut vynechaj: Option<&'static str> = None;
        let mut koniec: Option<&'static str> = None;
        let mut riadok: Option<&'static str> = None;
        match &mut f.faza {
            FazaFilmu::Spusta { od, plan } => {
                if teraz >= *od + if *plan { FILM_PLAN_MS } else { FILM_ZACIATOK_MS } {
                    vynechaj = Some("film_nezacal");
                }
            }
            FazaFilmu::Hra { ukony } => {
                if let Some(&(t, u)) = ukony.front()
                    && teraz >= t
                {
                    ukony.pop_front();
                    match u {
                        Pocas::Pauza | Pocas::Pokracuj => klavesy.push(Kluc::Ok),
                        Pocas::Vpred => klavesy.extend([Kluc::Vpravo; 3]),
                        Pocas::Vzad => klavesy.extend([Kluc::Vlavo; 2]),
                        Pocas::Stop => klavesy.push(Kluc::Stop),
                    }
                    riadok = Some(match u {
                        Pocas::Pauza => "pauza",
                        Pocas::Pokracuj => "pokracuj",
                        Pocas::Vpred => "posun_vpred",
                        Pocas::Vzad => "posun_vzad",
                        Pocas::Stop => "stop",
                    });
                    if u == Pocas::Stop {
                        f.faza = FazaFilmu::Konci { od: teraz };
                    }
                }
            }
            FazaFilmu::Konci { od } => {
                if teraz >= *od + FILM_STOP_MS {
                    vynechaj = Some("film_sa_nezastavil");
                }
            }
            FazaFilmu::PoKonci { od } => {
                if teraz >= *od + DALSI_DIEL_MS {
                    koniec = Some(if f.dalsi_diel { "ok" } else { "koniec_sam" });
                }
            }
        }
        for k in klavesy {
            self.kluc(k, teraz);
        }
        if let Some(r) = riadok {
            self.hlas(r, "");
        }
        if let Some(v) = koniec {
            self.koniec_filmu(v, teraz);
        }
        if let Some(d) = vynechaj {
            self.vynechaj(d, teraz);
        }
    }
}
