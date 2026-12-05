//! Titulky na obrazovke pre film zo servera médií S3 (S3-4) – vykreslenie udalostí z `media::titulky`
//! (WebVTT, SRT, ASS/SSA rozložené prúdom D) do roviny nad videom, spolu s OSD (najprv OSD, potom titulky).
//!
//! **Vzhľad:** biely text písma STONKA na polopriehľadnom čiernom podklade pod každým riadkom (zaužívaná prax
//! televíznych titulkov – text je čitateľný nad každým obrazom bez ohľadu na to, čo práve beží). Veľkosť je rez
//! `nadpis` stupnice TV, rastie teda s voľbou „veľkosť písma“ aj s rozmerom televízora. Farby zo súboru (WebVTT
//! triedy a `<c>`, SRT `<font color>`, ASS `\c`) sa použijú, len keď majú voči podkladu kontrast aspoň 4,5 : 1 – inak
//! sa zosvetlia. Tučné = hrubší ťah, podčiarknuté a prečiarknuté = čiara, kurzíva šikmým rezom písma STONKA (12°).
//!
//! **Poloha:** predvolene dole v strede bezpečnej plochy; pri zobrazenom OSD nad jeho panelom. WebVTT `line`,
//! `position`, `size`, `align` (zjednodušene podľa W3C WebVTT §7.2 – bez oblastí a zvislého textu), ASS zarovnanie
//! podľa číselnice (bez `\pos` a `\move`). Udalosti, ktoré by sa prekrývali, sa posunú nad seba. Všetko ostane
//! v bezpečnej ploche.
//!
//! **Chladný systém:** bez časovača – hostiteľ pošle čas ([`UdalostTitulkov::Cas`]), prekreslí sa len pri zmene
//! zobrazených udalostí a len ich oblasť; [`TitulkyS3::dalsia_zmena_ms`] povie, kedy nastane ďalšia zmena.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use orchidea_media::titulky::vtt::{RiadokVtt, ZarovnanieTextu, ZarovnanieVtt};
use orchidea_media::titulky::{Format, Poloha, Titulky};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kontrast::pomer;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::{Rez, StupnicaTv, TV_OKRAJ_X, TV_OKRAJ_Y};

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Krytie podkladu pod riadkom (190 z 255 ≈ 75 %).
pub const KRYTIE_PODKLADU: f32 = 190.0;
/// Farba podkladu nad bielym obrazom – najhorší prípad pre kontrast farebného textu.
const PODKLAD_NAD_BIELOU: u32 = 0x414141;
const BIELA: u32 = 0xFFFFFF;

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostTitulkov {
    /// nové titulky (po výbere v OSD a stiahnutí súboru); `None` = vypnuté
    Nove(Option<Box<Titulky>>),
    /// mediálny čas filmu (ms)
    Cas(u64),
    /// posun titulkov voči filmu (ms; kladný = neskôr)
    Posun(i64),
    /// horný okraj OSD ([`super::OsdS3::horny_okraj`]); `None` = OSD skryté
    Osd(Option<f32>),
    /// veľkosť titulkov z nastavení
    Velkost(super::VelkostTitulkov),
    /// obrazové titulky Blu-ray (PGS): `true` = zapnúť a vymazať rad (nová stopa alebo skok v čase), `false` =
    /// vypnúť
    ObrazoveTitulky(bool),
    /// segment PGS od prúdu D: druh (0x14–0x17, 0x80), dáta bez hlavičky, čas zobrazenia (ms)
    SegmentPgs { druh: u8, data: Vec<u8>, pts_ms: u64 },
}

/// Jeden kus textu s jedným formátom na riadku obrazovky.
#[derive(Debug, Clone, PartialEq)]
struct Kus {
    text: String,
    rez: Rez,
    farba: u32,
    podciarknute: bool,
    preciarknute: bool,
    kurziva: bool,
    /// posun pera za kusom (šírka vrátane rozostupu za posledným znakom)
    sirka: f32,
}

/// Posun pera za textom (šírka vrátane rozostupu za posledným znakom) – kusy a slová sa dajú sčítať.
fn posun(m: &Kreslic, text: &str, rez: Rez) -> f32 {
    if text.is_empty() { 0.0 } else { m.sirka(text, rez) + ROZOSTUP * rez.velkost }
}

/// Rozostup za znakom písma STONKA (podiel veľkosti) – `Pismo::posun`.
const ROZOSTUP: f32 = 0.14;

/// Šírka riadku z posunov kusov (bez rozostupu za posledným znakom).
fn sirka_riadku(kusy: &[Kus]) -> f32 {
    let s: f32 = kusy.iter().map(|k| k.sirka).sum();
    s - kusy.last().map_or(0.0, |k| ROZOSTUP * k.rez.velkost)
}

/// Riadok na obrazovke: kusy a ich poloha.
#[derive(Debug, Clone, PartialEq)]
struct Riadok {
    kusy: Vec<Kus>,
    x: f32,
    /// horný okraj podkladu
    y: f32,
    w: f32,
}

/// Titulky na obrazovke.
#[derive(Debug, Clone)]
pub struct TitulkyS3 {
    stupnica: StupnicaTv,
    titulky: Option<Box<Titulky>>,
    cas_ms: u64,
    posun_ms: i64,
    osd: Option<f32>,
    velkost: super::VelkostTitulkov,
    /// indexy zobrazených udalostí
    zobrazene: Vec<usize>,
    riadky: Vec<Riadok>,
    /// obrazové titulky PGS (zapnuté udalosťou `ObrazoveTitulky(true)`)
    pgs: Option<Box<super::titulky_pgs::TitulkyPgs>>,
}

/// Farby tried WebVTT (§5 – predvolené triedy farieb textu).
fn farba_triedy(t: &str) -> Option<u32> {
    Some(match t {
        "white" => 0xFFFFFF,
        "lime" => 0x00FF00,
        "cyan" => 0x00FFFF,
        "red" => 0xFF0000,
        "yellow" => 0xFFFF00,
        "magenta" => 0xFF00FF,
        "blue" => 0x0000FF,
        "black" => 0x000000,
        _ => return None,
    })
}

/// Farba čitateľná na podklade: ak nemá kontrast 4,5 : 1 voči podkladu nad bielym obrazom, zosvetlí sa.
pub fn citatelna_farba(f: u32) -> u32 {
    let mut a = 0u16;
    loop {
        let g = zmiesaj(f, BIELA, a.min(255) as u8);
        if a >= 255 || pomer(g, PODKLAD_NAD_BIELOU) >= 4.5 {
            return g;
        }
        a += 15;
    }
}

impl TitulkyS3 {
    pub fn nove(st: StupnicaTv) -> TitulkyS3 {
        TitulkyS3 {
            stupnica: st,
            titulky: None,
            cas_ms: 0,
            posun_ms: 0,
            osd: None,
            velkost: super::VelkostTitulkov::Stredne,
            zobrazene: Vec::new(),
            riadky: Vec::new(),
            pgs: None,
        }
    }

    /// Obrazové titulky PGS, ak sú zapnuté.
    pub fn pgs(&self) -> Option<&super::titulky_pgs::TitulkyPgs> {
        self.pgs.as_deref()
    }

    /// Rez písma titulkov.
    fn rez(&self, tucne: bool) -> Rez {
        let n = self.stupnica.nadpis;
        let q = self.velkost.nasobok();
        // nie menej ako popis stupnice (čitateľnosť), ťah s veľkosťou
        let velkost = (n.velkost * q).max(self.stupnica.popis.velkost);
        let hrubka = n.hrubka * velkost / n.velkost;
        Rez { meno: "titulky", velkost, hrubka: if tucne { hrubka * 1.4 } else { hrubka } }
    }

    /// Výška riadku (podklady susedných riadkov sa dotýkajú).
    fn vyska_riadku(&self) -> f32 {
        let r = self.rez(false);
        (HORE - DOLE) * r.velkost + self.stupnica.rozmer(12.0)
    }

    /// Čas v titulkoch (ns) – mediálny čas mínus posun.
    fn cas_ns(&self) -> i64 {
        (self.cas_ms as i64 - self.posun_ms).saturating_mul(1_000_000)
    }

    /// Texty zobrazených udalostí (na skúšky a čítačku obrazovky).
    pub fn text_na_obrazovke(&self) -> Vec<String> {
        let Some(t) = &self.titulky else { return Vec::new() };
        self.zobrazene.iter().map(|&i| t.udalosti[i].text()).collect()
    }

    /// Mediálny čas (ms) ďalšej zmeny zobrazených titulkov – hostiteľ môže dovtedy nič neposielať.
    pub fn dalsia_zmena_ms(&self) -> Option<u64> {
        let pgs = self.pgs.as_ref().and_then(|p| p.dalsia_zmena_ms());
        let text = self
            .titulky
            .as_ref()
            .and_then(|t| t.dalsia_zmena(self.cas_ns()))
            .map(|z| ((z / 1_000_000) + self.posun_ms).max(0) as u64);
        match (pgs, text) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Oblasť všetkých riadkov (s rezervou na vyhladenie); `None` = nič nezobrazené.
    fn oblast(&self) -> Option<Obdlznik> {
        let mut o: Option<(f32, f32, f32, f32)> = None;
        let h = self.vyska_riadku();
        for r in &self.riadky {
            let (x0, y0, x1, y1) = (r.x - 2.0, r.y - 2.0, r.x + r.w + 2.0, r.y + h + 2.0);
            o = Some(match o {
                None => (x0, y0, x1, y1),
                Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
            });
        }
        o.map(|(a, b, c, d)| Obdlznik::novy(a, b, c - a, d - b))
    }

    /// Odozva na udalosť: oblasť roviny na prekreslenie (body 1920 × 1080).
    pub fn udalost(&mut self, u: UdalostTitulkov) -> Option<Obdlznik> {
        let pgs = match &u {
            UdalostTitulkov::SegmentPgs { druh, data, pts_ms } => {
                return self.pgs.as_mut().and_then(|p| p.segment(*druh, data, *pts_ms));
            }
            UdalostTitulkov::ObrazoveTitulky(zapnut) => {
                let pred = self.pgs.as_ref().and_then(|p| p.oblast());
                self.pgs = zapnut.then(|| {
                    let mut p = Box::new(super::titulky_pgs::TitulkyPgs::nove());
                    p.nastav_posun(self.posun_ms);
                    p.nastav_cas(self.cas_ms);
                    p
                });
                return pred;
            }
            UdalostTitulkov::Cas(ms) => self.pgs.as_mut().and_then(|p| p.nastav_cas(*ms)),
            UdalostTitulkov::Posun(ms) => self.pgs.as_mut().and_then(|p| p.nastav_posun(*ms)),
            _ => None,
        };
        let text = self.udalost_textu(u);
        match (pgs, text) {
            (Some(a), Some(b)) => Some(a.spoj(&b)),
            (a, b) => a.or(b),
        }
    }

    /// Udalosť pre textové titulky.
    fn udalost_textu(&mut self, u: UdalostTitulkov) -> Option<Obdlznik> {
        let pred_oblast = self.oblast();
        let pred_riadky = std::mem::take(&mut self.riadky);
        // rozloženie (meranie textu) len pri zmene – čas chodí často
        let mut rozlozit = match u {
            UdalostTitulkov::Nove(t) => {
                self.titulky = t;
                true
            }
            UdalostTitulkov::Cas(ms) => {
                self.cas_ms = ms;
                false
            }
            UdalostTitulkov::Posun(ms) => {
                self.posun_ms = ms;
                false
            }
            UdalostTitulkov::Osd(y) => {
                let zmena = self.osd != y;
                self.osd = y;
                zmena
            }
            UdalostTitulkov::Velkost(v) => {
                let zmena = self.velkost != v;
                self.velkost = v;
                zmena
            }
            UdalostTitulkov::ObrazoveTitulky(_) | UdalostTitulkov::SegmentPgs { .. } => false,
        };
        let zobrazene: Vec<usize> = match &self.titulky {
            Some(t) => {
                // indexy udalostí viditeľných v čase (v_case vracia odkazy do zoznamu udalostí)
                let zaciatok = t.udalosti.as_ptr() as usize;
                let velkost = size_of::<orchidea_media::titulky::Titulok>();
                t.v_case(self.cas_ns())
                    .map(|u| (std::ptr::from_ref(u) as usize - zaciatok) / velkost)
                    .collect()
            }
            None => Vec::new(),
        };
        if zobrazene != self.zobrazene {
            self.zobrazene = zobrazene;
            rozlozit = true;
        }
        if !rozlozit {
            self.riadky = pred_riadky;
            return None;
        }
        self.rozloz();
        if self.riadky == pred_riadky {
            return None;
        }
        match (pred_oblast, self.oblast()) {
            (None, None) => None,
            (Some(a), None) | (None, Some(a)) => Some(a),
            (Some(a), Some(b)) => {
                let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
                let (x1, y1) = ((a.x + a.w).max(b.x + b.w), (a.y + a.h).max(b.y + b.h));
                Some(Obdlznik::novy(x0, y0, x1 - x0, y1 - y0))
            }
        }
    }

    /// Spodný okraj pre titulky (nad OSD, inak dole v bezpečnej ploche).
    fn spodok(&self) -> f32 {
        let dole = H - TV_OKRAJ_Y;
        match self.osd {
            Some(y) => (y - self.stupnica.rozmer(16.0)).min(dole),
            None => dole,
        }
    }

    /// Kusy jedného riadku zo súboru zalomené do šírky `w`.
    fn zalom(&self, m: &Kreslic, useky: &[orchidea_media::titulky::Usek], w: f32) -> Vec<Vec<Kus>> {
        // slová s formátom; medzera patrí k predchádzajúcemu slovu
        let mut slova: Vec<(String, &Format, bool)> = Vec::new();
        for u in useky {
            for (i, s) in u.text.split(' ').enumerate() {
                if i > 0
                    && let Some(p) = slova.last_mut()
                {
                    p.2 = true;
                }
                if !s.is_empty() {
                    slova.push((s.to_string(), &u.format, false));
                }
            }
        }
        let mut riadky: Vec<Vec<Kus>> = Vec::new();
        let mut riadok: Vec<Kus> = Vec::new();
        let mut sirka = 0.0;
        for (slovo, f, medzera) in slova {
            let kus = self.kus(m, &slovo, f);
            let medzera_w = posun(m, " ", kus.rez);
            if !riadok.is_empty() && sirka + kus.sirka - ROZOSTUP * kus.rez.velkost > w {
                riadky.push(std::mem::take(&mut riadok));
                sirka = 0.0;
            }
            sirka += kus.sirka;
            // susedné slová rovnakého formátu sa spoja do jedného kusu
            match riadok.last_mut() {
                Some(p)
                    if p.rez == kus.rez
                        && p.farba == kus.farba
                        && p.podciarknute == kus.podciarknute
                        && p.preciarknute == kus.preciarknute
                        && p.kurziva == kus.kurziva =>
                {
                    p.text.push_str(&kus.text);
                    p.sirka += kus.sirka;
                }
                _ => riadok.push(kus),
            }
            if medzera {
                let p = riadok.last_mut().expect("práve pridaný kus");
                p.text.push(' ');
                p.sirka += medzera_w;
                sirka += medzera_w;
            }
        }
        if !riadok.is_empty() {
            riadky.push(riadok);
        }
        // medzera na konci riadku sa nekreslí ani nepočíta
        for r in &mut riadky {
            if let Some(p) = r.last_mut()
                && p.text.ends_with(' ')
            {
                p.text.pop();
                p.sirka = posun(m, &p.text, p.rez);
            }
        }
        riadky
    }

    fn kus(&self, m: &Kreslic, text: &str, f: &Format) -> Kus {
        let rez = self.rez(f.tucne);
        let farba = f
            .farba
            .map(|c| c >> 8)
            .or_else(|| f.triedy.iter().find_map(|t| farba_triedy(t)))
            .map_or(BIELA, citatelna_farba);
        Kus {
            text: text.to_string(),
            rez,
            farba,
            podciarknute: f.podciarknute,
            preciarknute: f.preciarknute,
            kurziva: f.kurziva,
            sirka: posun(m, text, rez),
        }
    }

    /// Rozloží zobrazené udalosti na riadky s polohou.
    fn rozloz(&mut self) {
        self.riadky.clear();
        let Some(t) = &self.titulky else { return };
        let m = Kreslic::novy(1.0, 1.0, 1.0, 0);
        let st = &self.stupnica;
        let lh = self.vyska_riadku();
        let px = st.rozmer(16.0);
        let (bx0, bx1) = (TV_OKRAJ_X, W - TV_OKRAJ_X);
        let (hore, spodok) = (TV_OKRAJ_Y, self.spodok());
        let mut obsadene: Vec<(f32, f32)> = Vec::new();
        for &i in &self.zobrazene {
            let u = &t.udalosti[i];
            // oblasť udalosti: šírka, ľavý okraj, zarovnanie riadkov (−1 vľavo, 0 stred, 1 vpravo)
            let (w_obl, x_obl, zarovnanie) = match &u.poloha {
                Poloha::Vtt(n) => {
                    let w = (n.sirka / 100.0 * W).clamp(lh, bx1 - bx0);
                    let zar = match n.zarovnanie {
                        ZarovnanieTextu::Zaciatok | ZarovnanieTextu::Vlavo => -1,
                        ZarovnanieTextu::Koniec | ZarovnanieTextu::Vpravo => 1,
                        ZarovnanieTextu::Stred => 0,
                    };
                    let pozicia = n.pozicia.unwrap_or(match zar {
                        -1 => 0.0,
                        1 => 100.0,
                        _ => 50.0,
                    }) / 100.0
                        * W;
                    let zar_poz = n.zarovnanie_pozicie.unwrap_or(match zar {
                        -1 => ZarovnanieVtt::Zaciatok,
                        1 => ZarovnanieVtt::Koniec,
                        _ => ZarovnanieVtt::Stred,
                    });
                    let x = match zar_poz {
                        ZarovnanieVtt::Zaciatok => pozicia,
                        ZarovnanieVtt::Stred => pozicia - w / 2.0,
                        ZarovnanieVtt::Koniec => pozicia - w,
                    };
                    (w, x.clamp(bx0, bx1 - w), zar)
                }
                Poloha::Ass(a) => {
                    let w = (bx1 - bx0) * 0.8;
                    let stlpec = (a.zarovnanie.clamp(1, 9) as i32 - 1) % 3 - 1;
                    let x = match stlpec {
                        -1 => bx0,
                        1 => bx1 - w,
                        _ => (W - w) / 2.0,
                    };
                    (w, x, stlpec)
                }
                Poloha::Predvolena => {
                    let w = (bx1 - bx0) * 0.8;
                    (w, (W - w) / 2.0, 0)
                }
            };
            let mut riadky: Vec<Vec<Kus>> = Vec::new();
            for r in &u.riadky {
                riadky.extend(self.zalom(&m, r, w_obl - 2.0 * px));
            }
            if riadky.is_empty() {
                continue;
            }
            let vyska = riadky.len() as f32 * lh;
            // zvislá poloha: horný okraj bloku
            let y = match &u.poloha {
                Poloha::Vtt(n) => match n.riadok {
                    Some(RiadokVtt::Percenta(p)) => {
                        let y = p / 100.0 * H;
                        match n.zarovnanie_riadku.unwrap_or(ZarovnanieVtt::Zaciatok) {
                            ZarovnanieVtt::Zaciatok => y,
                            ZarovnanieVtt::Stred => y - vyska / 2.0,
                            ZarovnanieVtt::Koniec => y - vyska,
                        }
                    }
                    Some(RiadokVtt::Cislo(n)) if n >= 0 => hore + n as f32 * lh,
                    Some(RiadokVtt::Cislo(n)) => spodok - vyska - (-n - 1) as f32 * lh,
                    None => spodok - vyska,
                },
                Poloha::Ass(a) => match (a.zarovnanie.clamp(1, 9) - 1) / 3 {
                    2 => hore,
                    1 => (H - vyska) / 2.0,
                    _ => spodok - vyska,
                },
                Poloha::Predvolena => spodok - vyska,
            };
            let mut y = y.clamp(hore, (spodok - vyska).max(hore));
            // prekrytie s už umiestnenými blokmi – posun nad ne
            while let Some(&(o0, _)) = obsadene.iter().find(|&&(o0, o1)| y < o1 && y + vyska > o0) {
                y = o0 - vyska;
            }
            let y = y.max(hore);
            obsadene.push((y, y + vyska));
            for (j, kusy) in riadky.into_iter().enumerate() {
                let w_txt = sirka_riadku(&kusy);
                let w = w_txt + 2.0 * px;
                let x = match zarovnanie {
                    -1 => x_obl,
                    1 => x_obl + w_obl - w,
                    _ => x_obl + (w_obl - w) / 2.0,
                }
                .clamp(bx0, (bx1 - w).max(bx0));
                self.riadky.push(Riadok { kusy, x, y: y + j as f32 * lh, w });
            }
        }
    }

    /// Nakreslí titulky nad podklad farby `pod` (skúšky, návrh).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32, pod: u32) -> Kreslic {
        let mut k = Kreslic::novy(W, H, mierka, pod);
        self.kresli_do(&mut k, v);
        k
    }

    /// Nakreslí titulky do kresliča – **po OSD** (titulky sú nad jeho panelom, ale jeho clona by ich stmavila).
    pub fn kresli_do(&self, k: &mut Kreslic, _v: &Vzhlad) {
        if let Some(p) = &self.pgs {
            p.kresli_do(k);
        }
        let st = &self.stupnica;
        let lh = self.vyska_riadku();
        let px = st.rozmer(16.0);
        let rez = self.rez(false);
        for r in &self.riadky {
            k.obdlznik_a(r.x, r.y, r.w, lh, st.rozmer(6.0), 0x000000, KRYTIE_PODKLADU);
            let zakladna = r.y + st.rozmer(6.0) + HORE * rez.velkost;
            let mut x = r.x + px;
            for kus in &r.kusy {
                if kus.kurziva {
                    k.text_kurziva(&kus.text, x, zakladna, kus.rez, kus.farba);
                } else {
                    k.text(&kus.text, x, zakladna, kus.rez, kus.farba);
                }
                let hr = kus.rez.hrubka.max(2.0);
                let w = kus.sirka - ROZOSTUP * kus.rez.velkost;
                if kus.podciarknute {
                    k.obdlznik(x, zakladna + 0.12 * rez.velkost, w, hr, 0.0, kus.farba);
                }
                if kus.preciarknute {
                    k.obdlznik(x, zakladna - 0.45 * rez.velkost - hr / 2.0, w, hr, 0.0, kus.farba);
                }
                x += kus.sirka;
            }
        }
    }
}
