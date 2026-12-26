//! **H462 – stroj robota na meranie** (čistá logika, čas v ms od štartu procesu, deň a minúta dňa zvonku): rozvrh
//! blokov, úkony a ich kroky, film, ustúpenie pri zatvorenej bráne KLÍČA. Každé rozhodnutie je riadok `HYFA …`.

use super::scenar::{Ciel, Dlzka, Krok, PlanFilmu, Ukon};
use super::{BLOKY, DLZKA_BLOKU_MIN, OKNO_ZACIATKU_MIN};
use crate::hyfa::{Kluc, Signal, Stav, Vystup};
use std::collections::VecDeque;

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
        zaciatok: u64,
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
    Na { ciel: Ciel, do_ms: u64, mozno: bool, lyra: bool },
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

#[derive(Debug)]
struct Beh {
    blok: usize,
    ukony: VecDeque<Ukon>,
    ukon: Option<Aktualny>,
    ok: u32,
    vynechane: u32,
    filmov: u32,
    od: u64,
    dalsi: u64,
    start_min: u32,
    dlzka_min: u32,
    po_brane_ms: u64,
}

/// Stroj robota.
#[derive(Debug)]
pub struct Stroj {
    rozvrh: [Option<u32>; 4],
    stav: Stav,
    nahoda: Nahoda,
    vystup: Vec<Vystup>,
    hotove: [Option<i64>; 4],
    beh: Option<Beh>,
    posledny_stav: u64,
}

fn hhmm(m: u32) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

/// Minúta `m` je v [od, od + dlzka) (aj cez polnoc).
fn v_okne(m: u32, od: u32, dlzka: u32) -> bool {
    (m + 1440 - od) % 1440 < dlzka
}

fn plati(ciel: Ciel, r: &str, sig: Option<&Signal>) -> bool {
    match ciel {
        Ciel::ZameranieS3 => matches!(sig, Some(Signal::Zameranie(z)) if z.contains("MedialnyServer")),
        Ciel::S3Otvorene => sig == Some(&Signal::S3Otvorene),
        Ciel::S3Zatvorene => sig == Some(&Signal::S3Zatvorene),
        Ciel::Nahlad(t) => r.split_once("S3: náhľad menu – ").is_some_and(|(_, z)| z.contains(t)),
        Ciel::Panel(t) => r.split_once("S3: panel – ").is_some_and(|(_, z)| z.contains(t)),
        Ciel::Detail => {
            sig == Some(&Signal::Detail)
                || r.contains("S3: detail – polia")
                || r.contains("S3: prehrať seriál")
        }
        Ciel::Nahodne => r.contains("S3: náhodný výber – "),
    }
}

impl Stroj {
    pub fn novy(rozvrh: [Option<u32>; 4]) -> Stroj {
        Stroj {
            rozvrh,
            stav: Stav::default(),
            nahoda: Nahoda(0x9E37_79B9_7F4A_7C15),
            vystup: vec![Vystup::Riadok(format!(
                "HYFA ROBOT_MERANIE start rozvrh={} (H462) – typický deň, požiadavky ako človek",
                rozvrh.iter().map(|m| m.map_or("-".into(), hhmm)).collect::<Vec<_>>().join(",")
            ))],
            hotove: [None; 4],
            beh: None,
            posledny_stav: 0,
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
                && i < 4
            {
                self.hotove[i] = Some(d);
            }
        }
    }

    pub fn vezmi(&mut self) -> Vec<Vystup> {
        std::mem::take(&mut self.vystup)
    }

    fn kluc(&mut self, k: Kluc) {
        self.vystup.push(Vystup::Kluc(k));
    }

    fn riadok(&mut self, r: String) {
        self.vystup.push(Vystup::Riadok(r));
    }

    fn t(&self) -> String {
        self.stav.teplota.map_or("-".into(), |t| format!("{t:.1}"))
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
                    FazaFilmu::Hra { ukony, .. } => ukony.front().map_or(za(30_000), |(t, _)| *t),
                    _ => za(1_000),
                },
                (None, Some(Cakanie::Do(t))) => *t,
                (None, Some(Cakanie::Na { do_ms, .. })) => (*do_ms).min(za(5_000)),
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
            self.kluc(Kluc::Stop);
            self.kluc(Kluc::Domov);
        }
        if let Some(b) = self.beh.as_mut() {
            b.ukon = None;
            b.vynechane += 1;
            b.po_brane_ms = if dovod == "nudza" { PO_NUDZI_MS } else { 60_000 };
        }
    }

    fn film_mut(&mut self) -> Option<&mut Film> {
        self.beh.as_mut()?.ukon.as_mut()?.film.as_mut()
    }

    fn domov(&mut self, r: &str, teraz: u64) {
        let sig = crate::hyfa::signal(r);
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
            self.kluc(Kluc::Vpravo);
            self.kluc(Kluc::Spat);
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
                f.faza = FazaFilmu::Hra { zaciatok: teraz, ukony: Self::rozvrh_filmu(&f.plan, teraz) };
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
                    f.faza = FazaFilmu::Hra { zaciatok: teraz, ukony: Self::rozvrh_filmu(&f.plan, teraz) };
                }
                _ => {
                    stop = true;
                    f.faza = FazaFilmu::Konci { od: teraz };
                }
            },
            _ => {}
        }
        if stop {
            self.kluc(Kluc::Stop);
        }
        if oznacene {
            // OK trafilo Pozreté (titul nedostupný) – vrátiť tým istým tlačidlom
            self.kluc(Kluc::Ok);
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
            // posuny v prvej hodine filmu (dĺžku robot nevidí); Stop až po najdlhšom čase
            Dlzka::DoKonca(m) => (u64::from(m).min(60), u64::from(m)),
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
            b.filmov += 1;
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
        self.hlas("vynechane", &format!("dovod={dovod}"));
        if film.is_some() && self.stav.film {
            self.kluc(Kluc::Stop);
        }
        self.kluc(Kluc::Domov);
        let pauza = self.nahoda.medzi(60_000, 120_000);
        if let Some(b) = self.beh.as_mut() {
            b.ukon = None;
            b.vynechane += 1;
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
        let Some(i) = (0..4).find(|&i| {
            self.hotove[i] != Some(den) && self.rozvrh[i].is_some_and(|s| v_okne(m, s, OKNO_ZACIATKU_MIN))
        }) else {
            return;
        };
        let start = self.rozvrh[i].unwrap_or(m);
        // koniec: najdlhšie trvanie, najneskôr začiatok ďalšieho bloku
        let dlzka = (1..4)
            .filter_map(|j| self.rozvrh[(i + j) % 4].map(|s| (s + 1440 - start) % 1440))
            .filter(|&d| d > 0)
            .fold(DLZKA_BLOKU_MIN[i], u32::min);
        self.hotove[i] = Some(den);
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
            ukony,
            ukon: None,
            ok: 0,
            vynechane: 0,
            filmov: 0,
            od: teraz,
            dalsi: teraz,
            start_min: start,
            dlzka_min: dlzka,
            po_brane_ms: 0,
        });
    }

    fn dalsi_ukon(&mut self, teraz: u64) {
        let Some(b) = self.beh.as_mut() else { return };
        if teraz < b.dalsi {
            return;
        }
        let po_konci = self.stav.minuta_dna.is_some_and(|m| !v_okne(m, b.start_min, b.dlzka_min));
        if po_konci || b.ukony.is_empty() {
            let zvysne: Vec<&'static str> = b.ukony.drain(..).map(|u| u.meno).collect();
            for m in zvysne {
                self.riadok(format!(
                    "HYFA scenar=typicky_den ukon={m} vysledok=vynechane dovod=koniec_bloku"
                ));
                if let Some(b) = self.beh.as_mut() {
                    b.vynechane += 1;
                }
            }
            if let Some(b) = self.beh.take() {
                self.riadok(format!(
                    "HYFA ROBOT_MERANIE blok={} koniec ok={} vynechane={} filmov={} min={} – prestávka (H462)",
                    BLOKY[b.blok],
                    b.ok,
                    b.vynechane,
                    b.filmov,
                    teraz.saturating_sub(b.od) / 60_000
                ));
            }
            return;
        }
        // film človeka (bez klávesu po 30 min) – robot ho nezastaví, počká
        if self.stav.film {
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

    fn krok_ukonu(&mut self, teraz: u64) {
        if self.film_mut().is_some() {
            self.krok_filmu(teraz);
            return;
        }
        let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) else { return };
        match &u.cakanie {
            Some(Cakanie::Do(t)) if teraz < *t => return,
            Some(Cakanie::Na { do_ms, .. }) if teraz < *do_ms => return,
            Some(Cakanie::Na { ciel, mozno: false, .. }) => {
                let c = format!("bez_odozvy_{ciel:?}").replace(['(', ')', '"'], "");
                self.vynechaj(&c, teraz);
                return;
            }
            _ => {}
        }
        u.cakanie = None;
        let Some(k) = u.kroky.pop_front() else {
            let min = teraz.saturating_sub(u.od) / 60_000;
            self.hlas("ok", &format!("min={min}"));
            let pauza = self.nahoda.medzi(MEDZI_UKONMI.0, MEDZI_UKONMI.1);
            if let Some(b) = self.beh.as_mut() {
                b.ok += 1;
                b.ukon = None;
                b.dalsi = teraz + pauza;
            }
            return;
        };
        u.krok += 1;
        let cakanie = match k {
            Krok::Klavesy(v) => {
                u.nedavne.clear();
                for kl in v {
                    self.kluc(kl);
                }
                Cakanie::Do(teraz + self.nahoda.medzi(1_000, 3_000))
            }
            Krok::Pauza(od, do_) => Cakanie::Do(teraz + self.nahoda.medzi(od, do_)),
            // odpoveď už prišla počas pauzy po klávese
            Krok::Cakaj(ciel, _) | Krok::Mozno(ciel, _)
                if u.nedavne.iter().any(|(r, s)| plati(ciel, r, s.as_ref())) =>
            {
                u.nedavne.clear();
                Cakanie::Do(teraz + 500)
            }
            Krok::Cakaj(ciel, l) => Cakanie::Na { ciel, do_ms: teraz + l, mozno: false, lyra: false },
            Krok::Mozno(ciel, l) => Cakanie::Na { ciel, do_ms: teraz + l, mozno: true, lyra: false },
            Krok::Zobud if !self.stav.obraz => {
                self.kluc(Kluc::Spat);
                Cakanie::Do(teraz + 5_000)
            }
            Krok::Zobud => Cakanie::Do(teraz),
            Krok::Film(plan) => {
                self.kluc(Kluc::Ok);
                let plan_min = match plan.dlzka {
                    Dlzka::Min(m) => m.to_string(),
                    Dlzka::DoKonca(_) => "do_konca".into(),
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
                return;
            }
        };
        if let Some(u) = self.beh.as_mut().and_then(|b| b.ukon.as_mut()) {
            u.cakanie = Some(cakanie);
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
            FazaFilmu::Hra { ukony, .. } => {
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
            self.kluc(k);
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
