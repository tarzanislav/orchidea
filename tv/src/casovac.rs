//! **Časovač vypnutia** (fronta C bod 7; posudok Fable 25. 12.: „časovač vypnutia – po tomto diele, o 30 minút“;
//! tvorivý nápad Večerníček). Krabička sa po zvolenom čase vypne (ako Vypnúť – hostiteľ), alebo po skončení filmu.
//!
//! - [`Casovac`] – stav: voľba, koniec v milisekundách hodín hostiteľa, upozornenie minútu pred koncom (raz). Hostiteľ
//!   sa budí len na udalosti ([`Casovac::dalsie_zobudenie_ms`]) – nie každú sekundu (chladný systém); sekundy
//!   odpočítava len poslednú minútu, keď je upozornenie na obrazovke.
//! - [`OknoCasovaca`] – výber voľby ovládačom (Vypnutý, 15 min … 2 h, Po skončení filmu), aktuálny stav v podnadpise.
//! - [`kresli_upozornenie`] – panel dole: „Krabička sa o 45 s vypne“ a OK = ešte 15 minút.
//!
//! Časovač nič nikam neposiela ani neukladá – po reštarte je vypnutý.

use crate::kreslenie::Vzhlad;
use crate::napoveda::{self, Tlacidlo};
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::ikony_pocasia::{IkonaPocasia, farby_ikon};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{R_VELKE, StupnicaTv};
use orchidea_vzhlad::prvky_tv;

/// Výška plochy obrazovky TV v bodoch návrhu.
const H: f32 = 1080.0;

/// Upozornenie toľko sekúnd pred vypnutím.
pub const UPOZORNIT_S: u64 = 60;
/// OK na upozornení predĺži o toľko minút.
pub const PREDLZENIE_MIN: u16 = 15;

/// Voľba časovača.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolbaCasovaca {
    /// po toľkých minútach od nastavenia
    Minuty(u16),
    /// po skončení filmu (hostiteľ zavolá [`Casovac::koniec_filmu`])
    PoFilme,
}

/// Voľby v okne v poradí (prvá = vypnutý).
pub const VOLBY: [Option<VolbaCasovaca>; 8] = [
    None,
    Some(VolbaCasovaca::Minuty(15)),
    Some(VolbaCasovaca::Minuty(30)),
    Some(VolbaCasovaca::Minuty(45)),
    Some(VolbaCasovaca::Minuty(60)),
    Some(VolbaCasovaca::Minuty(90)),
    Some(VolbaCasovaca::Minuty(120)),
    Some(VolbaCasovaca::PoFilme),
];

/// Texty časovača (cs/sk/en).
pub const KATALOG: &[(&str, &str, &str, &str)] = &[
    ("casovac.nadpis", "Časovač vypnutí", "Časovač vypnutia", "Sleep timer"),
    ("casovac.vypnuty", "Vypnuto", "Vypnutý", "Off"),
    ("casovac.po_filme", "Po skončení filmu", "Po skončení filmu", "When the film ends"),
    (
        "casovac.zostava",
        "Krabička se vypne za {cas}",
        "Krabička sa vypne o {cas}",
        "The box turns off in {cas}",
    ),
    (
        "casovac.zostava_po_filme",
        "Krabička se vypne po skončení filmu",
        "Krabička sa vypne po skončení filmu",
        "The box turns off when the film ends",
    ),
    ("casovac.nenastaveny", "Časovač není nastaven", "Časovač nie je nastavený", "The timer is not set"),
    (
        "casovac.upozornenie",
        "Krabička se za {s} s vypne",
        "Krabička sa o {s} s vypne",
        "The box turns off in {s} s",
    ),
    ("casovac.minuty", "{m} min", "{m} min", "{m} min"),
    ("casovac.hodiny", "{h} h", "{h} h", "{h} h"),
    ("casovac.hodiny_minuty", "{h} h {m} min", "{h} h {m} min", "{h} h {m} min"),
];

/// Trvanie ako text: „15 min“, „1 h“, „1 h 30 min“.
pub fn trvanie(j: Jazyk, minuty: u16) -> String {
    let (h, m) = (minuty / 60, minuty % 60);
    match (h, m) {
        (0, m) => texty::text_s(j, "casovac.minuty", &[("m", &m.to_string())]),
        (h, 0) => texty::text_s(j, "casovac.hodiny", &[("h", &h.to_string())]),
        (h, m) => texty::text_s(j, "casovac.hodiny_minuty", &[("h", &h.to_string()), ("m", &m.to_string())]),
    }
}

/// Meno voľby v okne.
pub fn meno_volby(j: Jazyk, v: Option<VolbaCasovaca>) -> String {
    match v {
        None => texty::text(j, "casovac.vypnuty").to_string(),
        Some(VolbaCasovaca::Minuty(m)) => trvanie(j, m),
        Some(VolbaCasovaca::PoFilme) => texty::text(j, "casovac.po_filme").to_string(),
    }
}

/// Stav časovača v čase hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavCasovaca {
    Vypnuty,
    /// zostáva toľko sekúnd
    Zostava(u64),
    PoFilme,
}

impl StavCasovaca {
    /// Text stavu (podnadpis okna, hodnota v Nastaveniach): „Krabička sa vypne o 28 min“ – minúty nahor.
    pub fn text(self, j: Jazyk) -> String {
        match self {
            StavCasovaca::Vypnuty => texty::text(j, "casovac.nenastaveny").to_string(),
            StavCasovaca::Zostava(s) => {
                let cas = if s < 60 {
                    format!("{s} s")
                } else {
                    trvanie(j, s.div_ceil(60).min(u64::from(u16::MAX)) as u16)
                };
                texty::text_s(j, "casovac.zostava", &[("cas", &cas)])
            }
            StavCasovaca::PoFilme => texty::text(j, "casovac.zostava_po_filme").to_string(),
        }
    }
}

/// Čo má hostiteľ urobiť po [`Casovac::krok`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrokCasovaca {
    Nic,
    /// ukázať upozornenie (a odpočítavať sekundy) – raz pri vstupe do poslednej minúty
    Upozornit {
        zostava_s: u64,
    },
    /// čas vypršal – vypnúť krabičku (časovač sa tým zruší)
    Vypnut,
}

/// Stav časovača (hostiteľ drží jeden pre celý systém – Domov, filmy, rádiá).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Casovac {
    volba: Option<VolbaCasovaca>,
    koniec_ms: Option<u64>,
    upozornene: bool,
}

impl Casovac {
    /// Nastaví voľbu v čase `teraz_ms` (hodiny hostiteľa, monotónne); `None` = zrušiť.
    pub fn nastav(&mut self, volba: Option<VolbaCasovaca>, teraz_ms: u64) {
        self.volba = volba;
        self.upozornene = false;
        self.koniec_ms = match volba {
            Some(VolbaCasovaca::Minuty(m)) => Some(teraz_ms + u64::from(m) * 60_000),
            _ => None,
        };
    }

    pub fn volba(&self) -> Option<VolbaCasovaca> {
        self.volba
    }

    /// Stav v čase `teraz_ms`.
    pub fn stav(&self, teraz_ms: u64) -> StavCasovaca {
        match (self.volba, self.koniec_ms) {
            (Some(_), Some(k)) => StavCasovaca::Zostava(k.saturating_sub(teraz_ms).div_ceil(1000)),
            (Some(VolbaCasovaca::PoFilme), None) => StavCasovaca::PoFilme,
            _ => StavCasovaca::Vypnuty,
        }
    }

    /// Krok v čase `teraz_ms`: upozornenie raz pri vstupe do poslednej minúty, vypnutie na konci.
    pub fn krok(&mut self, teraz_ms: u64) -> KrokCasovaca {
        let Some(k) = self.koniec_ms else { return KrokCasovaca::Nic };
        if teraz_ms >= k {
            self.zrus();
            return KrokCasovaca::Vypnut;
        }
        let zostava_s = (k - teraz_ms).div_ceil(1000);
        if zostava_s <= UPOZORNIT_S && !self.upozornene {
            self.upozornene = true;
            return KrokCasovaca::Upozornit { zostava_s };
        }
        KrokCasovaca::Nic
    }

    /// Kedy sa má hostiteľ najneskôr zobudiť (ms od `teraz_ms`): pred upozornením na jeho začiatok, potom na koniec;
    /// `None` = nič nečaká (vypnutý alebo po filme).
    pub fn dalsie_zobudenie_ms(&self, teraz_ms: u64) -> Option<u64> {
        let k = self.koniec_ms?;
        let upozornenie = k.saturating_sub(UPOZORNIT_S * 1000);
        Some(if !self.upozornene && teraz_ms < upozornenie {
            upozornenie - teraz_ms
        } else {
            k.saturating_sub(teraz_ms)
        })
    }

    /// OK na upozornení: ešte [`PREDLZENIE_MIN`] minút od teraz (upozornenie znova pred novým koncom).
    pub fn predlz(&mut self, teraz_ms: u64) {
        if self.koniec_ms.is_some() {
            self.koniec_ms = Some(teraz_ms + u64::from(PREDLZENIE_MIN) * 60_000);
            self.upozornene = false;
        }
    }

    /// Film skončil (akokoľvek): pri voľbe „po skončení filmu“ sa začne posledná minúta – [`Casovac::krok`] hneď
    /// ukáže upozornenie (OK = ešte [`PREDLZENIE_MIN`] minút) a o [`UPOZORNIT_S`] s vypne; inak nič.
    pub fn koniec_filmu(&mut self, teraz_ms: u64) {
        if self.volba == Some(VolbaCasovaca::PoFilme) && self.koniec_ms.is_none() {
            self.koniec_ms = Some(teraz_ms + UPOZORNIT_S * 1000);
            self.upozornene = false;
        }
    }

    pub fn zrus(&mut self) {
        *self = Casovac::default();
    }
}

/// Riadok Domova hostiteľovi (správcovi systému – časovač beží tam, aj počas filmu a rádia): `CASOVAC 30`,
/// `CASOVAC po_filme`, `CASOVAC zrus`.
pub const RIADOK: &str = "CASOVAC";
/// OK na upozornení – riadok Domova hostiteľovi.
pub const RIADOK_PREDLZ: &str = "CASOVAC predlz";
/// Hostiteľ Domovu: posledná minúta (`CASOVAC_UPOZORNENIE <sekundy>`).
pub const RIADOK_UPOZORNENIE: &str = "CASOVAC_UPOZORNENIE";
/// Hostiteľ Domovu: časovač skončil alebo sa zrušil (Domov zmaže svoj stav – riadok v Nastaveniach).
pub const RIADOK_ZRUSENY: &str = "CASOVAC_ZRUSENY";

/// Príkaz z riadku Domova.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazCasovaca {
    Nastav(Option<VolbaCasovaca>),
    Predlz,
}

/// Riadok pre voľbu (`CASOVAC 30` …).
pub fn riadok_volby(v: Option<VolbaCasovaca>) -> String {
    match v {
        None => format!("{RIADOK} zrus"),
        Some(VolbaCasovaca::PoFilme) => format!("{RIADOK} po_filme"),
        Some(VolbaCasovaca::Minuty(m)) => format!("{RIADOK} {m}"),
    }
}

/// Riadok Domova → príkaz; iný riadok `None`. Minúty len z [`VOLBY`] (iné číslo sa zahodí).
pub fn prikaz_z_riadku(r: &str) -> Option<PrikazCasovaca> {
    let slovo = r.trim().strip_prefix(RIADOK)?.strip_prefix(' ')?;
    match slovo {
        "zrus" => Some(PrikazCasovaca::Nastav(None)),
        "po_filme" => Some(PrikazCasovaca::Nastav(Some(VolbaCasovaca::PoFilme))),
        "predlz" => Some(PrikazCasovaca::Predlz),
        n => {
            let v = Some(VolbaCasovaca::Minuty(n.parse().ok()?));
            VOLBY.contains(&v).then_some(PrikazCasovaca::Nastav(v))
        }
    }
}

/// `CASOVAC_UPOZORNENIE <s>` → sekundy; iný riadok `None`.
pub fn upozornenie_z_riadku(r: &str) -> Option<u64> {
    r.trim().strip_prefix(RIADOK_UPOZORNENIE)?.strip_prefix(' ')?.parse().ok()
}

/// Výsledok klávesu v okne časovača.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AkciaCasovaca {
    Nic,
    /// zmena zamerania – prekresliť [`OknoCasovaca::oblast`]
    Prekresli,
    /// Späť – zavrieť bez zmeny
    Zavriet,
    /// OK – nastaviť voľbu (hostiteľ zavolá [`Casovac::nastav`]) a zavrieť
    Nastav(Option<VolbaCasovaca>),
}

/// Okno výberu časovača: zoznam [`VOLBY`] v jednom stĺpci, pri väčšom písme v dvoch (◀ ▶ medzi nimi), zameraná
/// voľba, platná voľba (krúžok).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OknoCasovaca {
    zamerana: usize,
    platna: usize,
    stlpcov: usize,
}

impl OknoCasovaca {
    /// Okno s platnou voľbou `aktualna` (zameraná je ona) pre stupnicu `st` a plochu širokú `sirka`.
    pub fn nove(aktualna: Option<VolbaCasovaca>, st: &StupnicaTv, sirka: f32) -> OknoCasovaca {
        let platna = VOLBY.iter().position(|v| *v == aktualna).unwrap_or(0);
        let _ = sirka;
        OknoCasovaca { zamerana: platna, platna, stlpcov: stlpcov(st) }
    }

    /// Stĺpcov volieb (1, pri väčšom písme 2).
    pub fn stlpcov(&self) -> usize {
        self.stlpcov
    }

    pub fn zamerana(&self) -> usize {
        self.zamerana
    }

    pub fn kluc(&mut self, k: Kluc) -> AkciaCasovaca {
        match k {
            Kluc::Hore if self.zamerana > 0 => {
                self.zamerana -= 1;
                AkciaCasovaca::Prekresli
            }
            Kluc::Dole if self.zamerana + 1 < VOLBY.len() => {
                self.zamerana += 1;
                AkciaCasovaca::Prekresli
            }
            Kluc::Zaciatok if self.zamerana != 0 => {
                self.zamerana = 0;
                AkciaCasovaca::Prekresli
            }
            Kluc::Koniec if self.zamerana + 1 != VOLBY.len() => {
                self.zamerana = VOLBY.len() - 1;
                AkciaCasovaca::Prekresli
            }
            // dva stĺpce: ◀ ▶ do susedného (rovnaký riadok)
            Kluc::Vpravo if self.stlpcov == 2 && self.zamerana + radov(2) < VOLBY.len() => {
                self.zamerana += radov(2);
                AkciaCasovaca::Prekresli
            }
            Kluc::Vlavo if self.stlpcov == 2 && self.zamerana >= radov(2) => {
                self.zamerana -= radov(2);
                AkciaCasovaca::Prekresli
            }
            Kluc::Ok => AkciaCasovaca::Nastav(VOLBY[self.zamerana]),
            Kluc::Spat | Kluc::Domov => AkciaCasovaca::Zavriet,
            _ => AkciaCasovaca::Nic,
        }
    }

    /// Riadok nápovedy okna.
    pub fn riadok_napovedy(&self) -> Vec<(Tlacidlo, &'static str)> {
        vec![(Tlacidlo::Ok, "napoveda.vybrat"), (Tlacidlo::Spat, "napoveda.zrusit")]
    }

    /// Obdĺžnik okna na ploche širokej `sirka` (v strede, výška podľa počtu volieb).
    pub fn oblast(st: &StupnicaTv, sirka: f32) -> Obdlznik {
        let r = |b: f32| st.rozmer(b);
        let n = stlpcov(st);
        let h = (ram(st) + radov(n) as f32 * vyska_riadku(st)).min(H - 2.0 * st.okraj_y());
        let w = r(if n == 1 { 760.0 } else { 1240.0 }).min(sirka - 2.0 * st.okraj_x());
        Obdlznik::novy(((sirka - w) / 2.0).round(), ((H - h) / 2.0).round(), w, h)
    }

    /// Nakreslí okno na hotový obraz `k` (hostiteľ pod ním stmaví obrazovku clonou); `stav` – podnadpis.
    pub fn kresli(&self, k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32, stav: StavCasovaca) {
        let (t, j) = (v.tema, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let o = Self::oblast(st, sirka);
        k.tien(o.x, o.y, o.w, o.h, R_VELKE, 32.0, t.tien.max(6));
        k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
        let p = r(40.0);
        let (x0, w) = (o.x + p, o.w - 2.0 * p);
        // nadpis s mesiačikom (noc) a stav
        let ik = (st.nadpis.velkost * 1.3).round();
        let zn = o.y + p + HORE * st.nadpis.velkost;
        orchidea_vzhlad::ikony_pocasia::kresli(
            k,
            IkonaPocasia::JasnoNoc,
            x0,
            zn - st.nadpis.velkost * 1.15,
            ik,
            &farby_ikon(t),
        );
        let tx = x0 + ik + r(16.0);
        let nadpis = prvky_tv::skrat_na(k, texty::text(j, "casovac.nadpis"), x0 + w - tx, st.nadpis);
        k.text(&nadpis, tx, zn, st.nadpis, t.text);
        let zs = zn - DOLE * st.nadpis.velkost + r(8.0) + HORE * st.popis.velkost;
        k.text(&prvky_tv::skrat_na(k, &stav.text(j), w, st.popis), x0, zs, st.popis, t.text_druhy);
        // voľby (v dvoch stĺpcoch po riadkoch: stĺpec = index / radov)
        let rh = vyska_riadku(st);
        let hore = zs - DOLE * st.popis.velkost + r(24.0);
        let dno = o.y + o.h - p - napoveda::vyska_pasu(st);
        let vyber = zmiesaj(t.plocha_vyssia, t.akcent, 70);
        let (n_st, n_r) = (self.stlpcov, radov(self.stlpcov));
        let medzera = r(24.0);
        let ws = (w - (n_st - 1) as f32 * medzera) / n_st as f32;
        for (i, volba) in VOLBY.iter().enumerate() {
            let (c, rad) = (i / n_r, i % n_r);
            let y = hore + rad as f32 * rh;
            if y + rh > dno + 0.5 {
                continue;
            }
            let (x0, w) = (x0 + c as f32 * (ws + medzera), ws);
            let (ry, rhv) = (y, rh - r(6.0));
            let zamerana = i == self.zamerana;
            if zamerana {
                k.obdlznik(x0, ry, w, rhv, r(12.0), vyber);
            }
            let rk = (st.text.velkost * 0.42).round();
            let (cx, cy) = (x0 + r(16.0) + rk, ry + rhv / 2.0);
            if i == self.platna {
                k.kruh(cx, cy, rk, t.text);
            } else {
                let hr = r(4.0).max(3.0);
                k.ram(
                    cx - rk + hr / 2.0,
                    cy - rk + hr / 2.0,
                    2.0 * rk - hr,
                    2.0 * rk - hr,
                    rk - hr / 2.0,
                    hr,
                    t.text,
                );
            }
            let tx = cx + rk + r(16.0);
            let meno = prvky_tv::skrat_na(k, &meno_volby(j, *volba), x0 + w - r(16.0) - tx, st.text);
            k.text(&meno, tx, zakladna_v_strede(ry, rhv, st.text), st.text, t.text);
            if zamerana {
                prvky_tv::zameranie(k, t, x0, ry, w, rhv, r(12.0));
            }
        }
        // nápoveda dole v okne
        let polozky: Vec<orchidea_vzhlad::napoveda::Polozka> = self
            .riadok_napovedy()
            .iter()
            .map(|(tl, kl)| orchidea_vzhlad::napoveda::Polozka::nova(*tl, texty::text(j, kl)))
            .collect();
        let z = orchidea_vzhlad::napoveda::zakladna_v_pase(st, o.y + o.h - p);
        orchidea_vzhlad::napoveda::kresli(
            k,
            t,
            st,
            x0,
            x0 + w,
            z,
            &polozky,
            orchidea_vzhlad::napoveda::Zarovnanie::Vlavo,
        );
    }
}

fn vyska_riadku(st: &StupnicaTv) -> f32 {
    (HORE - DOLE) * st.text.velkost + st.rozmer(24.0)
}

/// Výška okna bez riadkov volieb: okraje, nadpis, stav, nápoveda.
fn ram(st: &StupnicaTv) -> f32 {
    let r = |b: f32| st.rozmer(b);
    let hlavicka = (HORE - DOLE) * st.nadpis.velkost + r(8.0) + (HORE - DOLE) * st.popis.velkost + r(24.0);
    2.0 * r(40.0) + hlavicka + napoveda::vyska_pasu(st)
}

/// Riadkov volieb pri `stlpcov` stĺpcoch.
fn radov(stlpcov: usize) -> usize {
    VOLBY.len().div_ceil(stlpcov.max(1))
}

/// Stĺpcov volieb: jeden, keď sa všetky voľby zmestia pod seba do bezpečnej plochy, inak dva.
fn stlpcov(st: &StupnicaTv) -> usize {
    if ram(st) + VOLBY.len() as f32 * vyska_riadku(st) <= H - 2.0 * st.okraj_y() { 1 } else { 2 }
}

/// Obdĺžnik upozornenia pred vypnutím (dole v strede plochy širokej `sirka`).
pub fn oblast_upozornenia(st: &StupnicaTv, sirka: f32) -> Obdlznik {
    let r = |b: f32| st.rozmer(b);
    let h = r(40.0) + (HORE - DOLE) * st.text.velkost + r(12.0) + napoveda::vyska_pasu(st) + r(24.0);
    let w = r(900.0).min(sirka - 2.0 * st.okraj_x());
    Obdlznik::novy(((sirka - w) / 2.0).round(), (H - st.okraj_y() - h).round(), w, h)
}

/// Nakreslí upozornenie „Krabička sa o 45 s vypne“ s nápovedou OK = ešte 15 minút (nepriehľadný panel – aj nad film).
pub fn kresli_upozornenie(k: &mut Kreslic, v: &Vzhlad, st: &StupnicaTv, sirka: f32, zostava_s: u64) {
    let (t, j) = (v.tema, v.jazyk);
    let r = |b: f32| st.rozmer(b);
    let o = oblast_upozornenia(st, sirka);
    k.tien(o.x, o.y, o.w, o.h, R_VELKE, 24.0, t.tien.max(6));
    k.obdlznik(o.x, o.y, o.w, o.h, R_VELKE, t.plocha_vyssia);
    k.ram_dnu(o.x, o.y, o.w, o.h, R_VELKE, 2.0, t.okraj_silny);
    let p = r(28.0);
    let ik = (st.text.velkost * 1.5).round();
    let zt = o.y + r(20.0) + HORE * st.text.velkost;
    orchidea_vzhlad::ikony_pocasia::kresli(
        k,
        IkonaPocasia::JasnoNoc,
        o.x + p,
        zt - st.text.velkost * 1.2,
        ik,
        &farby_ikon(t),
    );
    let tx = o.x + p + ik + r(16.0);
    let text = texty::text_s(j, "casovac.upozornenie", &[("s", &zostava_s.to_string())]);
    k.text(&prvky_tv::skrat_na(k, &text, o.x + o.w - p - tx, st.text), tx, zt, st.text, t.text);
    let polozky =
        [orchidea_vzhlad::napoveda::Polozka::nova(Tlacidlo::Ok, texty::text(j, "napoveda.predlzit"))];
    let z = orchidea_vzhlad::napoveda::zakladna_v_pase(st, o.y + o.h - r(16.0));
    orchidea_vzhlad::napoveda::kresli(
        k,
        t,
        st,
        tx,
        o.x + o.w - p,
        z,
        &polozky,
        orchidea_vzhlad::napoveda::Zarovnanie::Vlavo,
    );
}

#[cfg(test)]
mod skusky {
    use super::*;

    const MIN: u64 = 60_000;

    #[test]
    fn casovac_upozorni_raz_a_vypne() {
        let mut c = Casovac::default();
        assert_eq!(c.stav(0), StavCasovaca::Vypnuty);
        assert_eq!(c.krok(0), KrokCasovaca::Nic);
        assert_eq!(c.dalsie_zobudenie_ms(0), None);
        c.nastav(Some(VolbaCasovaca::Minuty(30)), 1_000);
        assert_eq!(c.stav(1_000), StavCasovaca::Zostava(30 * 60));
        // zobudí sa až minútu pred koncom, nie skôr
        assert_eq!(c.dalsie_zobudenie_ms(1_000), Some(29 * MIN));
        assert_eq!(c.krok(1_000 + 10 * MIN), KrokCasovaca::Nic);
        assert_eq!(c.krok(1_000 + 29 * MIN), KrokCasovaca::Upozornit { zostava_s: 60 });
        assert_eq!(c.krok(1_000 + 29 * MIN + 500), KrokCasovaca::Nic, "upozornenie len raz");
        assert_eq!(c.dalsie_zobudenie_ms(1_000 + 29 * MIN + 30_000), Some(30_000));
        assert_eq!(c.krok(1_000 + 30 * MIN), KrokCasovaca::Vypnut);
        assert_eq!(c.stav(1_000 + 30 * MIN), StavCasovaca::Vypnuty, "po vypnutí zrušený");
    }

    #[test]
    fn casovac_predlzenie_a_po_filme() {
        let mut c = Casovac::default();
        c.nastav(Some(VolbaCasovaca::Minuty(15)), 0);
        assert!(matches!(c.krok(14 * MIN + 10_000), KrokCasovaca::Upozornit { .. }));
        c.predlz(14 * MIN + 20_000);
        assert_eq!(c.stav(14 * MIN + 20_000), StavCasovaca::Zostava(15 * 60));
        assert!(matches!(c.krok(28 * MIN + 30_000), KrokCasovaca::Upozornit { .. }), "nové upozornenie");
        let pred = c;
        c.koniec_filmu(28 * MIN + 40_000);
        assert_eq!(c, pred, "pri minútach koniec filmu nič");
        c.nastav(Some(VolbaCasovaca::PoFilme), 0);
        assert_eq!(c.stav(5 * MIN), StavCasovaca::PoFilme);
        assert_eq!(c.krok(500 * MIN), KrokCasovaca::Nic, "po filme len koncom filmu");
        assert_eq!(c.dalsie_zobudenie_ms(0), None);
        // koniec filmu: posledná minúta – upozornenie hneď, vypnutie o minútu, OK predĺži
        c.koniec_filmu(600 * MIN);
        assert_eq!(c.stav(600 * MIN), StavCasovaca::Zostava(60));
        assert_eq!(c.krok(600 * MIN), KrokCasovaca::Upozornit { zostava_s: 60 });
        c.koniec_filmu(600 * MIN + 5_000);
        assert_eq!(c.stav(600 * MIN + 5_000), StavCasovaca::Zostava(55), "druhý koniec filmu termín nemení");
        assert_eq!(c.krok(601 * MIN), KrokCasovaca::Vypnut);
        c.nastav(Some(VolbaCasovaca::PoFilme), 0);
        c.koniec_filmu(0);
        c.predlz(10_000);
        assert_eq!(c.stav(10_000), StavCasovaca::Zostava(15 * 60));
        c.nastav(Some(VolbaCasovaca::Minuty(30)), 0);
        c.nastav(None, 0);
        assert_eq!(c.krok(31 * MIN), KrokCasovaca::Nic, "zrušený");
    }

    #[test]
    fn casovac_riadky_protokolu() {
        for v in VOLBY {
            assert_eq!(prikaz_z_riadku(&riadok_volby(v)), Some(PrikazCasovaca::Nastav(v)), "{v:?}");
        }
        assert_eq!(prikaz_z_riadku(RIADOK_PREDLZ), Some(PrikazCasovaca::Predlz));
        for r in
            ["CASOVAC 7", "CASOVAC", "CASOVAC x", "CASOVACE 30", "CASOVAC 30 navyse", "CASOVAC 99999999999"]
        {
            assert_eq!(prikaz_z_riadku(r), None, "{r}");
        }
        assert_eq!(upozornenie_z_riadku("CASOVAC_UPOZORNENIE 60"), Some(60));
        assert_eq!(upozornenie_z_riadku("CASOVAC_UPOZORNENIE"), None);
        assert_eq!(upozornenie_z_riadku(RIADOK_ZRUSENY), None);
    }

    #[test]
    fn casovac_okno_klavesy() {
        let st = StupnicaTv::REFERENCNA;
        let mut o = OknoCasovaca::nove(Some(VolbaCasovaca::Minuty(30)), &st, 1920.0);
        assert_eq!(o.stlpcov(), 1);
        assert_eq!(o.zamerana(), 2);
        assert_eq!(o.kluc(Kluc::Dole), AkciaCasovaca::Prekresli);
        assert_eq!(o.kluc(Kluc::Ok), AkciaCasovaca::Nastav(Some(VolbaCasovaca::Minuty(45))));
        assert_eq!(o.kluc(Kluc::Zaciatok), AkciaCasovaca::Prekresli);
        assert_eq!(o.kluc(Kluc::Hore), AkciaCasovaca::Nic, "na začiatku nič");
        assert_eq!(o.kluc(Kluc::Ok), AkciaCasovaca::Nastav(None));
        assert_eq!(o.kluc(Kluc::Koniec), AkciaCasovaca::Prekresli);
        assert_eq!(o.kluc(Kluc::Dole), AkciaCasovaca::Nic, "na konci nič");
        assert_eq!(o.kluc(Kluc::Ok), AkciaCasovaca::Nastav(Some(VolbaCasovaca::PoFilme)));
        assert_eq!(o.kluc(Kluc::Spat), AkciaCasovaca::Zavriet);
        assert_eq!(OknoCasovaca::nove(None, &st, 1920.0).zamerana(), 0);
        // dva stĺpce: ◀ ▶ o riadok vedľa
        let mut o = OknoCasovaca::nove(Some(VolbaCasovaca::Minuty(15)), &st, 1920.0);
        o.stlpcov = 2;
        assert_eq!(o.kluc(Kluc::Vpravo), AkciaCasovaca::Prekresli);
        assert_eq!(o.zamerana(), 5);
        assert_eq!(o.kluc(Kluc::Vpravo), AkciaCasovaca::Nic);
        assert_eq!(o.kluc(Kluc::Vlavo), AkciaCasovaca::Prekresli);
        assert_eq!(o.zamerana(), 1);
    }

    #[test]
    fn casovac_texty() {
        assert_eq!(trvanie(Jazyk::Sk, 15), "15 min");
        assert_eq!(trvanie(Jazyk::Sk, 60), "1 h");
        assert_eq!(trvanie(Jazyk::Sk, 90), "1 h 30 min");
        assert_eq!(StavCasovaca::Zostava(27 * 60 + 1).text(Jazyk::Sk), "Krabička sa vypne o 28 min");
        assert_eq!(StavCasovaca::Zostava(45).text(Jazyk::Sk), "Krabička sa vypne o 45 s");
        assert_eq!(StavCasovaca::Zostava(45).text(Jazyk::En), "The box turns off in 45 s");
        for j in Jazyk::VSETKY {
            for v in VOLBY {
                assert!(!meno_volby(j, v).is_empty());
            }
        }
    }
}
