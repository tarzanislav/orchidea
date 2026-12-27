//! **H68 (vlákno A, 7. 12. 2026) – API tokeny zadané v krabičke** (kľúč TMDB, služba sledovania pozretého – adresa
//! a token) bez zberača. Dve obrazovky; ukladá a overuje hostiteľ (KLÍČ, `api_tokeny.rs`):
//!
//! - [`ObrazovkaSparovania`] – **zadanie z telefónu alebo PC v domácej sieti** (hlavná cesta – dlhý reťazec sa
//!   nepíše ovládačom): adresa krabičky v sieti a jednorazový 6-miestny kód; v prehliadači sa na tej istej adrese
//!   zadajú všetky tokeny naraz. Hostiteľ posiela stav (čaká, overuje, uložené, nesprávny kód, vypršal) a raz za
//!   minútu zostávajúce minúty – obrazovka nemá časovač (chladný systém).
//! - [`ZadanieApi`] – **zadanie ovládačom** (alebo klávesnicou USB) cez spoločné [`ZadanieTextu`]: kľúč TMDB jeden
//!   krok, služba dva (adresa, token); kľúč a token sú skryté (body a len naposledy napísaný znak).
//!
//! Tokeny ani adresa služby sa nezapisujú do záznamu: `Debug` ich nevypíše. Vzhľad doladí vlákno C (zmeny `H68`).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use crate::zadanie::{DruhKlavesnice, OdozvaZadania, Pole, UdalostZadania, ZadanieTextu};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::fmt;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najdlhší kľúč TMDB a token (znaky) – rovnako ako `sklenik_korene::sledovanie`.
pub const NAJDLHSI_TOKEN: usize = 1024;

/// Ktorý API token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhApi {
    /// kľúč TMDB (plagáty v češtine, slovenčine, angličtine)
    Tmdb,
    /// služba sledovania pozretého (adresa a token)
    Sledovanie,
}

// ---------------------------------------------------------------------------------------------------------------
// zadanie z telefónu alebo PC
// ---------------------------------------------------------------------------------------------------------------

/// Stav spárovania od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavSparovania {
    /// stránka čaká na kód a tokeny
    Caka,
    /// prišli tokeny so správnym kódom – overujú sa a ukladajú
    Overuje,
    /// uložené (server v sieti sa vypol)
    Ulozene,
    /// nesprávny kód – zostáva pokusov
    ZlyKod(u32),
    /// kód vypršal (10 min) – OK = nový kód
    Vyprsal,
    /// priveľa nesprávnych kódov – OK = nový kód
    Zablokovane,
    /// krabička nemá adresu v sieti – OK = skúsiť znova
    BezSiete,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdalostSparovania {
    /// nová adresa a kód (server beží), platnosť v minútach
    Kod {
        adresa: String,
        kod: String,
        minut: u32,
    },
    Stav(StavSparovania),
    /// zostávajúce minúty (raz za minútu)
    Minut(u32),
    Kluc(Kluc),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazSparovania {
    /// nový kód (server znova)
    NovyKod,
    /// zavrieť (server sa vypne)
    Zavriet,
}

/// Odozva obrazovky spárovania.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct OdozvaSparovania {
    pub prikaz: Option<PrikazSparovania>,
    pub prekresli: Option<Obdlznik>,
}

/// Rozloženie obrazovky spárovania (body 1920 × 1080).
#[derive(Debug, Clone, Copy, PartialEq)]
struct RozlozenieSp {
    panel: Obdlznik,
    p: f32,
    /// účarie nadpisu
    nadpis: f32,
    /// krátke kroky (jeden riadok popisu) – pri veľkom písme, aby sa zmestili adresa aj kód
    kratke: bool,
    /// účarie kroku 1
    krok1: f32,
    /// riadok adresy (veľké písmo)
    adresa: Obdlznik,
    krok2: f32,
    kod: Obdlznik,
    /// riadok stavu (popis)
    stav: Obdlznik,
    tlacidlo: Obdlznik,
}

fn rozloz_sp(st: &StupnicaTv) -> RozlozenieSp {
    let r = |b: f32| st.rozmer(b);
    let w = r(1200.0).min(W - 2.0 * st.okraj_x());
    let p = r(48.0).min(56.0);
    let tlacidlo_h = r(72.0).max((HORE - DOLE) * st.text.velkost + r(16.0));
    let nadpis_h = (HORE - DOLE) * st.nadpis.velkost;
    let adresa_h = nadpis_h + r(16.0);
    let stav_h = (HORE - DOLE) * st.popis.velkost + r(12.0);
    let krok_h = |kratke: bool| {
        if kratke { rozstup_riadkov(st.popis) + r(8.0) } else { 2.0 * rozstup_riadkov(st.text) + r(12.0) }
    };
    let pevne = |kratke: bool| {
        2.0 * p
            + nadpis_h
            + r(24.0)
            + 2.0 * krok_h(kratke)
            + adresa_h
            + r(24.0)
            + r(16.0)
            + stav_h
            + r(24.0)
            + tlacidlo_h
    };
    let dostupne = H - 2.0 * st.okraj_y();
    // dlaždice kódu 168 bodov pri referencii; keď sa nezmestia aspoň 120, kroky sú krátke (jeden riadok popisu)
    let kratke = pevne(false) + r(120.0) > dostupne;
    let kod_h = r(168.0).min(dostupne - pevne(kratke)).max(st.text.velkost * 2.0);
    let h = (pevne(kratke) + kod_h).min(dostupne);
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h);
    let x = panel.x + p;
    let vnutri = w - 2.0 * p;
    let nadpis = panel.y + p + HORE * st.nadpis.velkost;
    let krok_rez = if kratke { st.popis } else { st.text };
    let mut y = panel.y + p + nadpis_h + r(24.0);
    let krok1 = y + HORE * krok_rez.velkost;
    y += krok_h(kratke);
    let adresa = Obdlznik::novy(x, y, vnutri, adresa_h);
    y += adresa_h + r(24.0);
    let krok2 = y + HORE * krok_rez.velkost;
    y += krok_h(kratke);
    let kod = Obdlznik::novy(x, y, vnutri, kod_h);
    y += kod_h + r(16.0);
    let stav = Obdlznik::novy(x, y, vnutri, stav_h);
    y += stav_h + r(24.0);
    let tw = r(360.0).min(vnutri);
    let tlacidlo = Obdlznik::novy(x + (vnutri - tw) / 2.0, y, tw, tlacidlo_h);
    RozlozenieSp { panel, p, nadpis, kratke, krok1, adresa, krok2, kod, stav, tlacidlo }
}

/// Obrazovka **Zadať z telefónu alebo PC**.
#[derive(Debug, Clone)]
pub struct ObrazovkaSparovania {
    stupnica: StupnicaTv,
    roz: RozlozenieSp,
    adresa: Option<String>,
    kod: Option<String>,
    minut: u32,
    stav: StavSparovania,
}

impl ObrazovkaSparovania {
    /// Nová obrazovka – kým hostiteľ nepošle kód, čaká (bez kódu).
    pub fn nova(st: StupnicaTv) -> ObrazovkaSparovania {
        ObrazovkaSparovania {
            stupnica: st,
            roz: rozloz_sp(&st),
            adresa: None,
            kod: None,
            minut: 0,
            stav: StavSparovania::Caka,
        }
    }

    pub fn stav(&self) -> StavSparovania {
        self.stav
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    /// Kód na obrazovke (na skúšky).
    pub fn kod(&self) -> Option<&str> {
        self.kod.as_deref()
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    /// Popis tlačidla podľa stavu.
    fn tlacidlo(&self) -> &'static str {
        match self.stav {
            StavSparovania::Vyprsal | StavSparovania::Zablokovane => "nastavenia.api.novy_kod",
            StavSparovania::BezSiete => "nastavenia.api.znova",
            StavSparovania::Ulozene => "nastavenia.api.hotovo",
            _ => "nastavenia.api.zavriet",
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostSparovania) -> OdozvaSparovania {
        let nic = OdozvaSparovania::default();
        match u {
            UdalostSparovania::Kod { adresa, kod, minut } => {
                self.adresa = Some(adresa);
                self.kod = Some(kod);
                self.minut = minut;
                self.stav = StavSparovania::Caka;
                OdozvaSparovania { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSparovania::Stav(s) => {
                if s == self.stav {
                    return nic;
                }
                self.stav = s;
                if matches!(s, StavSparovania::BezSiete) {
                    self.adresa = None;
                    self.kod = None;
                }
                OdozvaSparovania { prikaz: None, prekresli: Self::cela() }
            }
            UdalostSparovania::Minut(m) => {
                if m == self.minut || self.stav != StavSparovania::Caka {
                    self.minut = m;
                    return nic;
                }
                self.minut = m;
                let o = self.roz.stav;
                OdozvaSparovania { prikaz: None, prekresli: Some(Obdlznik::novy(o.x, o.y, o.w, o.h)) }
            }
            UdalostSparovania::Kluc(Kluc::Spat) => {
                OdozvaSparovania { prikaz: Some(PrikazSparovania::Zavriet), prekresli: None }
            }
            UdalostSparovania::Kluc(Kluc::Ok) => {
                let prikaz = match self.stav {
                    StavSparovania::Vyprsal | StavSparovania::Zablokovane | StavSparovania::BezSiete => {
                        PrikazSparovania::NovyKod
                    }
                    // počas overovania OK nič nezavrie (výsledok príde o chvíľu)
                    StavSparovania::Overuje => return nic,
                    _ => PrikazSparovania::Zavriet,
                };
                OdozvaSparovania { prikaz: Some(prikaz), prekresli: None }
            }
            UdalostSparovania::Kluc(_) => nic,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let vnutri = pn.w - 2.0 * ro.p;
        k.text(
            &skrat_text(&k, texty::text(j, "nastavenia.api.telefon"), vnutri, st.nadpis),
            x,
            ro.nadpis,
            st.nadpis,
            t.text,
        );
        // text na `riadkov` riadkov (textom, inak popisom); keď sa nezmestí, krátka verzia (jeden riadok popisu)
        let pis = |k: &mut Kreslic, kluc: &str, kratky: &str, z: f32, riadkov: usize| {
            let rezy = if ro.kratke { vec![st.popis] } else { vec![st.text, st.popis] };
            let s = texty::text(j, kluc);
            for rez in rezy {
                let riadky = prvky_tv::zalom(k, s, vnutri, rez);
                if riadky.len() <= riadkov {
                    let mut y = z;
                    for riadok in riadky {
                        k.text(&riadok, x, y, rez, t.text);
                        y += rozstup_riadkov(rez);
                    }
                    return;
                }
            }
            k.text(&skrat_text(k, texty::text(j, kratky), vnutri, st.popis), x, z, st.popis, t.text);
        };
        match (&self.adresa, &self.kod, self.stav) {
            (_, _, StavSparovania::BezSiete) | (None, _, _) | (_, None, _) => {
                let kl = if self.stav == StavSparovania::BezSiete {
                    "nastavenia.api.bez_siete"
                } else {
                    "nastavenia.api.spustam"
                };
                // adresa ani kód nie sú – text smie mať 3 riadky
                pis(&mut k, kl, kl, ro.krok1, 3);
            }
            (Some(adresa), Some(kod), _) => {
                let n = if ro.kratke { 1 } else { 2 };
                pis(&mut k, "nastavenia.api.krok1", "nastavenia.api.krok1_kratko", ro.krok1, n);
                let a = ro.adresa;
                let z = zakladna_v_strede(a.y, a.h, st.nadpis);
                k.text_v_strede(&skrat_text(&k, adresa, a.w, st.nadpis), a.x, a.w, z, st.nadpis, t.text);
                pis(&mut k, "nastavenia.api.krok2", "nastavenia.api.krok2_kratko", ro.krok2, n);
                crate::s3::parovanie::dlazdice_kodu(&mut k, v, st, kod, ro.kod);
            }
        }
        // riadok stavu
        let stav = match self.stav {
            StavSparovania::Caka if self.kod.is_some() => {
                if self.minut > 1 {
                    texty::text_s(j, "nastavenia.api.plati_min", &[("min", &self.minut.to_string())])
                } else {
                    texty::text(j, "nastavenia.api.plati_menej").to_string()
                }
            }
            StavSparovania::Caka => String::new(),
            StavSparovania::Overuje => texty::text(j, "nastavenia.api.overuje").to_string(),
            StavSparovania::Ulozene => texty::text(j, "nastavenia.api.ulozene").to_string(),
            StavSparovania::ZlyKod(n) => texty::text_s(j, "nastavenia.api.zly_kod", &[("n", &n.to_string())]),
            StavSparovania::Vyprsal => texty::text(j, "nastavenia.api.vyprsal").to_string(),
            StavSparovania::Zablokovane => texty::text(j, "nastavenia.api.zablokovane").to_string(),
            StavSparovania::BezSiete => String::new(),
        };
        if !stav.is_empty() {
            let s = ro.stav;
            let farba = match self.stav {
                StavSparovania::ZlyKod(_) | StavSparovania::Zablokovane => t.chyba,
                _ => t.text,
            };
            let z = zakladna_v_strede(s.y, s.h, st.popis);
            k.text_v_strede(&skrat_text(&k, &stav, s.w, st.popis), s.x, s.w, z, st.popis, farba);
        }
        // jediné tlačidlo (zamerané)
        let b = ro.tlacidlo;
        k.obdlznik(b.x, b.y, b.w, b.h, b.h / 2.0, zmiesaj(t.plocha_vyssia, t.akcent, 70));
        let popis = texty::text(j, self.tlacidlo());
        k.text_v_strede(
            &skrat_text(&k, popis, b.w - r(24.0), st.text),
            b.x,
            b.w,
            zakladna_v_strede(b.y, b.h, st.text),
            st.text,
            t.text,
        );
        prvky_tv::zameranie(&mut k, t, b.x, b.y, b.w, b.h, b.h / 2.0);
        k
    }
}

/// Text skrátený na šírku `w` (výpustka na konci).
fn skrat_text(k: &Kreslic, t: &str, w: f32, rez: orchidea_vzhlad::miery::Rez) -> String {
    crate::s3::detail::skrat(k, t, w, rez)
}

// ---------------------------------------------------------------------------------------------------------------
// zadanie ovládačom
// ---------------------------------------------------------------------------------------------------------------

/// Zadané hodnoty – `Debug` ich nevypíše.
#[derive(Clone, PartialEq, Eq)]
pub enum ZadaneApi {
    Tmdb(String),
    Sledovanie { adresa: String, token: String },
}

impl fmt::Debug for ZadaneApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZadaneApi::Tmdb(_) => write!(f, "ZadaneApi::Tmdb(…)"),
            ZadaneApi::Sledovanie { .. } => write!(f, "ZadaneApi::Sledovanie(…)"),
        }
    }
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostApi {
    Kluc(Kluc),
    /// hostiteľ hodnotu neprijal: pole (0 = kľúč TMDB / adresa, 1 = token) a kľúč textu hlásenia
    Chyba(usize, &'static str),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazApi {
    /// overiť a uložiť (obrazovka ukazuje „Overujem a ukladám…“)
    Uloz(ZadaneApi),
    /// Späť počas overovania – výsledok zahodiť
    ZrusOverenie,
    Zavriet,
}

/// Odozva zadania.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaApi {
    pub prikaz: Option<PrikazApi>,
    pub prekresli: Option<Obdlznik>,
}

#[derive(Clone)]
enum KrokApi {
    Pole(usize, Box<ZadanieTextu>),
    Overujem,
}

/// Zadanie kľúča TMDB alebo služby sledovania ovládačom.
#[derive(Clone)]
pub struct ZadanieApi {
    stupnica: StupnicaTv,
    druh: DruhApi,
    hodnoty: Vec<String>,
    krok: KrokApi,
}

impl fmt::Debug for ZadanieApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let krok = match &self.krok {
            KrokApi::Pole(i, z) => format!("pole {i}, znakov {}", z.dlzka()),
            KrokApi::Overujem => "overujem".into(),
        };
        f.debug_struct("ZadanieApi").field("druh", &self.druh).field("krok", &krok).finish()
    }
}

fn pole_api(druh: DruhApi, i: usize) -> Pole {
    let posledne = druh == DruhApi::Tmdb || i == 1;
    let potvrdit = if posledne { "iptv.zdroj.ulozit" } else { "iptv.zdroj.dalej" };
    let (nadpis, navod, klavesnica, skryte) = match (druh, i) {
        (DruhApi::Tmdb, _) => {
            ("nastavenia.api.tmdb_kluc", "nastavenia.api.tmdb_navod", DruhKlavesnice::Text, true)
        }
        (DruhApi::Sledovanie, 0) => {
            ("nastavenia.api.adresa", "nastavenia.api.adresa_navod", DruhKlavesnice::Adresa, false)
        }
        (DruhApi::Sledovanie, _) => {
            ("nastavenia.api.token", "nastavenia.api.token_navod", DruhKlavesnice::Text, true)
        }
    };
    Pole {
        nadpis,
        navod: Some(navod),
        napoveda: None,
        klavesnica,
        skryte,
        povinne: true,
        // H455: kľúče a adresy – číslica píše číslicu prvú
        udaje: true,
        potvrdit,
        spat: if i == 0 { "s3.spat_zrusit" } else { "iptv.zdroj.spat_krok" },
    }
}

impl ZadanieApi {
    pub fn nove(st: StupnicaTv, druh: DruhApi) -> ZadanieApi {
        let mut z = ZadanieApi { stupnica: st, druh, hodnoty: Vec::new(), krok: KrokApi::Overujem };
        z.otvor(0, None);
        z
    }

    pub fn druh(&self) -> DruhApi {
        self.druh
    }

    /// Zadanie práve ukázaného poľa (na skúšky a pre hostiteľa – písanie z klávesnice).
    pub fn zadanie(&self) -> Option<&ZadanieTextu> {
        match &self.krok {
            KrokApi::Pole(_, z) => Some(z),
            KrokApi::Overujem => None,
        }
    }

    /// Píše sa text (kláves USB = znak)?
    pub fn pise_text(&self) -> bool {
        matches!(self.krok, KrokApi::Pole(..))
    }

    fn poli(&self) -> usize {
        if self.druh == DruhApi::Tmdb { 1 } else { 2 }
    }

    fn otvor(&mut self, i: usize, chyba: Option<&'static str>) {
        let mut z =
            ZadanieTextu::nove(self.stupnica, pole_api(self.druh, i), None).s_najdlhsou(NAJDLHSI_TOKEN);
        if self.poli() > 1 {
            z = z.s_krokom(i as u8 + 1, self.poli() as u8);
        }
        // adresa sa dá opraviť (nie je tajná); kľúč a token sa píšu vždy znova
        if i == 0
            && self.druh == DruhApi::Sledovanie
            && let Some(a) = self.hodnoty.first()
        {
            z = ZadanieTextu::nove(self.stupnica, pole_api(self.druh, 0), Some(a))
                .s_najdlhsou(NAJDLHSI_TOKEN);
            z = z.s_krokom(1, 2);
        }
        if let Some(ch) = chyba {
            z.udalost(UdalostZadania::Chyba(ch));
        }
        self.krok = KrokApi::Pole(i, Box::new(z));
    }

    fn cela() -> Option<Obdlznik> {
        Some(Obdlznik::novy(0.0, 0.0, W, H))
    }

    fn zadane(&self) -> ZadaneApi {
        let h = |i: usize| self.hodnoty.get(i).cloned().unwrap_or_default();
        match self.druh {
            DruhApi::Tmdb => ZadaneApi::Tmdb(h(0)),
            DruhApi::Sledovanie => ZadaneApi::Sledovanie { adresa: h(0), token: h(1) },
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostApi) -> OdozvaApi {
        let nic = OdozvaApi::default();
        match u {
            UdalostApi::Chyba(pole, text) => {
                if !matches!(self.krok, KrokApi::Overujem) {
                    return nic;
                }
                self.otvor(pole.min(self.poli() - 1), Some(text));
                OdozvaApi { prikaz: None, prekresli: Self::cela() }
            }
            UdalostApi::Kluc(k) => match &mut self.krok {
                KrokApi::Pole(i, z) => {
                    let i = *i;
                    match z.udalost(UdalostZadania::Kluc(k)) {
                        OdozvaZadania::Nic => nic,
                        OdozvaZadania::Prekresli(o) => OdozvaApi { prikaz: None, prekresli: Some(o) },
                        OdozvaZadania::Hotovo(t) => {
                            if self.hodnoty.len() <= i {
                                self.hodnoty.resize(i + 1, String::new());
                            }
                            self.hodnoty[i] = t.trim().to_string();
                            if i + 1 < self.poli() {
                                self.otvor(i + 1, None);
                                OdozvaApi { prikaz: None, prekresli: Self::cela() }
                            } else {
                                self.krok = KrokApi::Overujem;
                                OdozvaApi {
                                    prikaz: Some(PrikazApi::Uloz(self.zadane())),
                                    prekresli: Self::cela(),
                                }
                            }
                        }
                        OdozvaZadania::Spat => {
                            if i == 0 {
                                OdozvaApi { prikaz: Some(PrikazApi::Zavriet), prekresli: None }
                            } else {
                                self.otvor(i - 1, None);
                                OdozvaApi { prikaz: None, prekresli: Self::cela() }
                            }
                        }
                    }
                }
                KrokApi::Overujem => match k {
                    Kluc::Spat => {
                        self.otvor(self.poli() - 1, None);
                        OdozvaApi { prikaz: Some(PrikazApi::ZrusOverenie), prekresli: Self::cela() }
                    }
                    _ => nic,
                },
            },
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        if let KrokApi::Pole(_, z) = &self.krok {
            return z.kresli(v, mierka);
        }
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let w = r(960.0).min(W - 2.0 * st.okraj_x());
        let p = r(40.0).min(56.0);
        let h = 2.0 * p + (HORE - DOLE) * st.nadpis.velkost + r(32.0) + 2.0 * rozstup_riadkov(st.text);
        let (x, y) = ((W - w) / 2.0, (H - h) / 2.0);
        prvky_tv::panel(&mut k, t, x, y, w, h, None, st.text);
        let nadpis = match self.druh {
            DruhApi::Tmdb => "nastavenia.api.tmdb_kluc",
            DruhApi::Sledovanie => "nastavenia.api.sledovanie",
        };
        let vnutri = w - 2.0 * p;
        k.text(
            &skrat_text(&k, texty::text(j, nadpis), vnutri, st.nadpis),
            x + p,
            y + p + HORE * st.nadpis.velkost,
            st.nadpis,
            t.text,
        );
        let z = y + p + (HORE - DOLE) * st.nadpis.velkost + r(32.0) + HORE * st.text.velkost;
        k.text(
            &skrat_text(&k, texty::text(j, "nastavenia.api.overuje"), vnutri, st.text),
            x + p,
            z,
            st.text,
            t.text,
        );
        let spat = texty::text(j, "iptv.zdroj.spat_upravit");
        k.text(
            &skrat_text(&k, spat, vnutri, st.popis),
            x + p,
            z + rozstup_riadkov(st.text),
            st.popis,
            t.text_druhy,
        );
        k
    }
}

/// Text riadka Nastavení so stavom tokenu: „zadaný (…abcd)“ / „nezadaný“.
pub fn text_stavu(j: Jazyk, maska: Option<&str>) -> String {
    match maska {
        Some(m) if m.chars().count() > 1 => {
            format!("{} ({m})", texty::text(j, "nastavenia.api.zadany"))
        }
        Some(_) => texty::text(j, "nastavenia.api.zadany").to_string(),
        None => texty::text(j, "nastavenia.api.nezadany").to_string(),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn sparovanie_stavy_a_prikazy() {
        let mut o = ObrazovkaSparovania::nova(StupnicaTv::REFERENCNA);
        assert_eq!(o.stav(), StavSparovania::Caka);
        assert!(
            o.udalost(UdalostSparovania::Kod {
                adresa: "http://192.168.1.5".into(),
                kod: "123 456".into(),
                minut: 10
            })
            .prekresli
            .is_some()
        );
        assert_eq!(o.kod(), Some("123 456"));
        // odpočet: rovnaká minúta nič, inak len riadok stavu
        assert_eq!(o.udalost(UdalostSparovania::Minut(10)).prekresli, None);
        assert!(o.udalost(UdalostSparovania::Minut(9)).prekresli.is_some());
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Dole)), OdozvaSparovania::default());
        o.udalost(UdalostSparovania::Stav(StavSparovania::Overuje));
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Ok)).prikaz, None, "počas overovania nič");
        o.udalost(UdalostSparovania::Stav(StavSparovania::Vyprsal));
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Ok)).prikaz, Some(PrikazSparovania::NovyKod));
        o.udalost(UdalostSparovania::Stav(StavSparovania::Ulozene));
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Ok)).prikaz, Some(PrikazSparovania::Zavriet));
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Spat)).prikaz, Some(PrikazSparovania::Zavriet));
        o.udalost(UdalostSparovania::Stav(StavSparovania::BezSiete));
        assert_eq!(o.kod(), None);
        assert_eq!(o.udalost(UdalostSparovania::Kluc(Kluc::Ok)).prikaz, Some(PrikazSparovania::NovyKod));
    }

    fn pis(z: &mut ZadanieApi, t: &str) {
        for c in t.chars() {
            z.udalost(UdalostApi::Kluc(Kluc::Znak(c)));
        }
    }

    #[test]
    fn zadanie_tmdb_a_sluzby_skryte_a_kroky() {
        const KLUC: &str = "0123456789abcdef0123456789abcdef";
        let mut z = ZadanieApi::nove(StupnicaTv::REFERENCNA, DruhApi::Tmdb);
        assert!(z.pise_text() && z.zadanie().unwrap().pole().skryte);
        pis(&mut z, KLUC);
        // skryté: body a len posledný znak
        let zobr = z.zadanie().unwrap().zobrazeny_text();
        assert!(!zobr.contains("0123") && zobr.ends_with('f'), "{zobr}");
        assert!(!format!("{z:?}").contains("0123"));
        let o = z.udalost(UdalostApi::Kluc(Kluc::Ok));
        assert_eq!(o.prikaz, Some(PrikazApi::Uloz(ZadaneApi::Tmdb(KLUC.into()))));
        assert!(!format!("{o:?}").contains("0123"));
        // chyba od hostiteľa: späť do poľa s hlásením
        z.udalost(UdalostApi::Chyba(0, "nastavenia.api.chyba.neplatne"));
        assert!(z.zadanie().unwrap().ukazuje_chybu());
        assert_eq!(z.udalost(UdalostApi::Kluc(Kluc::Spat)).prikaz, Some(PrikazApi::Zavriet));
        // dlhý token v4 (≈ 220 znakov) sa zmestí
        let mut z = ZadanieApi::nove(StupnicaTv::REFERENCNA, DruhApi::Tmdb);
        pis(&mut z, &"e".repeat(300));
        assert_eq!(z.zadanie().unwrap().dlzka(), 300);
        // služba: adresa (viditeľná), token (skrytý), Späť z tokenu na adresu s textom
        let mut s = ZadanieApi::nove(StupnicaTv::REFERENCNA, DruhApi::Sledovanie);
        assert!(!s.zadanie().unwrap().pole().skryte);
        pis(&mut s, "sluzba.example");
        s.udalost(UdalostApi::Kluc(Kluc::Ok));
        assert!(s.zadanie().unwrap().pole().skryte);
        s.udalost(UdalostApi::Kluc(Kluc::Spat));
        assert_eq!(s.zadanie().unwrap().zobrazeny_text(), "sluzba.example");
        // písanie presunie zameranie na potvrdenie (Zmaz vráti text)
        pis(&mut s, "x");
        s.udalost(UdalostApi::Kluc(Kluc::Zmaz));
        s.udalost(UdalostApi::Kluc(Kluc::Ok));
        pis(&mut s, "tajny-token");
        let o = s.udalost(UdalostApi::Kluc(Kluc::Ok));
        assert_eq!(
            o.prikaz,
            Some(PrikazApi::Uloz(ZadaneApi::Sledovanie {
                adresa: "sluzba.example".into(),
                token: "tajny-token".into()
            }))
        );
        assert!(!s.pise_text());
        // Späť počas overovania – zrušiť a späť na token
        assert_eq!(s.udalost(UdalostApi::Kluc(Kluc::Spat)).prikaz, Some(PrikazApi::ZrusOverenie));
        assert!(s.pise_text());
        assert_eq!(text_stavu(Jazyk::Sk, Some("…cdef")), "zadaný (…cdef)");
        assert_eq!(text_stavu(Jazyk::Sk, None), "nezadaný");
    }
}
