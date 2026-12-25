//! Zadanie textu ovládačom: pole s textom a klávesnica na obrazovke – stačí ovládač so šípkami a OK. Hostiteľ môže
//! posielať aj znaky priamo (`Kluc::Znak` z USB klávesnice alebo z číslic ovládača písaných ako v SMS)
//! a `Kluc::Zmaz`. Používa ho zadanie adresy servera médií S3 aj pridanie zdroja IPTV.
//!
//! Dve klávesnice: **adresa** (číslice, malé písmená, `: . / -`, „http://“, „https://“) a **text** (malé a veľké
//! písmená, znaky, medzera – pre mená a heslá). **Skryté pole** (heslo) ukáže body a len naposledy napísaný znak
//! (do ďalšieho stlačenia – bez časovača, chladný systém).
//!
//! **Text poľa sa nikde nezapisuje do záznamu:** `Debug` ho nevypíše.

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_pismo::zmiesaj;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::{Rez, StupnicaTv};
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::fmt;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najdlhší text (znaky).
pub const NAJDLHSIA: usize = 200;

/// Klávesnica na obrazovke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhKlavesnice {
    /// adresa: číslice, malé písmená, `: . / -`, „http://“, „https://“
    Adresa,
    /// text: malé a veľké písmená, znaky, medzera
    Text,
}

/// Čo pole znamená (texty sú kľúče katalógu `texty`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pole {
    pub nadpis: &'static str,
    /// návod pod nadpisom (pri veľkom písme sa vynechá)
    pub navod: Option<&'static str>,
    /// nápoveda v prázdnom poli
    pub napoveda: Option<&'static str>,
    pub klavesnica: DruhKlavesnice,
    /// heslo – ukážu sa body
    pub skryte: bool,
    /// prázdne pole sa nedá potvrdiť
    pub povinne: bool,
    /// popis klávesu potvrdenia (Hotovo, Ďalej, Uložiť)
    pub potvrdit: &'static str,
    /// riadok pod klávesnicou (Späť – zrušiť, Späť – predchádzajúci krok)
    pub spat: &'static str,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdalostZadania {
    Kluc(Kluc),
    /// hostiteľ text neprijal – ukáže sa hlásenie (kľúč textu), text ostane na úpravu
    Chyba(&'static str),
}

/// Odozva zadania.
#[derive(Clone, PartialEq)]
pub enum OdozvaZadania {
    Nic,
    Prekresli(Obdlznik),
    /// potvrdený text (adresa bez medzier na krajoch, ostatné presne)
    Hotovo(String),
    /// Späť – zrušiť alebo krok späť (rozhodne volajúci)
    Spat,
}

impl fmt::Debug for OdozvaZadania {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OdozvaZadania::Nic => write!(f, "Nic"),
            OdozvaZadania::Prekresli(o) => write!(f, "Prekresli({o:?})"),
            OdozvaZadania::Hotovo(_) => write!(f, "Hotovo(…)"),
            OdozvaZadania::Spat => write!(f, "Spat"),
        }
    }
}

/// Strana textovej klávesnice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strana {
    Male,
    Velke,
    Znaky,
}

/// Kláves klávesnice na obrazovke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Klavesa {
    Znak(char),
    Vloz(&'static str),
    Medzera,
    Strana(Strana),
    Zmaz,
    Hotovo,
}

/// Rady klávesnice: kláves a jeho šírka v jednotkách (rad má 10 jednotiek). Spodný rad má vždy 4 klávesy, aby
/// zameranie pri zmene strany ostalo na mieste.
///
/// **H420:** textová klávesnica je QWERTZ pri slovenskom a českom rozložení klávesnice (`qwertz`), QWERTY pri
/// anglickom – rovnako ako USB klávesnica (`crate::klavesnica`); adresa ostáva QWERTY (adresy sú latinkou bez
/// diakritiky, rad „http://“).
fn rady(druh: DruhKlavesnice, strana: Strana, qwertz: bool) -> Vec<Vec<(Klavesa, usize)>> {
    let znaky = |s: &str| s.chars().map(|c| (Klavesa::Znak(c), 1)).collect::<Vec<_>>();
    let velke = |s: &str| s.chars().map(|c| (Klavesa::Znak(c.to_ascii_uppercase()), 1)).collect::<Vec<_>>();
    let pismena = |s: &str| if strana == Strana::Velke { velke(s) } else { znaky(s) };
    match druh {
        DruhKlavesnice::Adresa => vec![
            znaky("1234567890"),
            znaky("qwertyuiop"),
            znaky("asdfghjkl:"),
            znaky("zxcvbnm./-"),
            vec![
                (Klavesa::Vloz("http://"), 3),
                (Klavesa::Vloz("https://"), 3),
                (Klavesa::Zmaz, 2),
                (Klavesa::Hotovo, 2),
            ],
        ],
        DruhKlavesnice::Text => {
            let spodny = |a: Strana, b: Strana| {
                vec![
                    (Klavesa::Strana(a), 2),
                    (Klavesa::Strana(b), 2),
                    (Klavesa::Zmaz, 3),
                    (Klavesa::Hotovo, 3),
                ]
            };
            match strana {
                Strana::Znaky => vec![
                    znaky("1234567890"),
                    znaky("!#%*+=?:()"),
                    znaky("[]<>;,'\"/_"),
                    {
                        let mut r = znaky(".-@&$~|");
                        r.push((Klavesa::Medzera, 3));
                        r
                    },
                    spodny(Strana::Male, Strana::Velke),
                ],
                _ => vec![
                    znaky("1234567890"),
                    pismena(if qwertz { "qwertzuiop" } else { "qwertyuiop" }),
                    pismena("asdfghjkl_"),
                    pismena(if qwertz { "yxcvbnm.-/" } else { "zxcvbnm.-/" }),
                    spodny(if strana == Strana::Velke { Strana::Male } else { Strana::Velke }, Strana::Znaky),
                ],
            }
        }
    }
}

/// Rozloženie (závisí len od stupnice, nie od jazyka ani od klávesnice – obe majú 5 radov po 10 jednotiek).
#[derive(Debug, Clone, PartialEq)]
struct Rozlozenie {
    panel: Obdlznik,
    p: f32,
    nadpis: f32,
    /// účarie prvého riadku návodu (návod sa pri veľkom písme vynechá)
    navod: Option<f32>,
    pole: Obdlznik,
    chyba: f32,
    klavesnica: Obdlznik,
    jednotka: f32,
    medzera: f32,
    klaves_h: f32,
    /// účarie riadku „Späť – zrušiť“ (pri veľkom písme sa vynechá)
    spat: Option<f32>,
}

fn rozloz(st: &StupnicaTv) -> Rozlozenie {
    let r = |b: f32| st.rozmer(b);
    let (u, g) = (r(76.0), r(12.0));
    let sirka = 10.0 * u + 9.0 * g;
    let p = r(40.0).min(56.0);
    let dostupne = H - 2.0 * st.okraj_y();
    let navod_h = st.text.velkost + rozstup_riadkov(st.text) - orchidea_pismo::DOLE * st.text.velkost;
    let pole_h = st.text.velkost + r(40.0);
    let chyba_h = rozstup_riadkov(st.text);
    let spat_h = r(24.0) + st.popis.velkost;
    let pevne = |navod: bool, spat: bool| {
        p + st.nadpis.velkost
            + if navod { r(24.0) + navod_h } else { 0.0 }
            + r(28.0)
            + pole_h
            + r(12.0)
            + chyba_h
            + r(16.0)
            + if spat { spat_h } else { 0.0 }
            + p
    };
    let klavesnica = |kh: f32| 5.0 * kh + 4.0 * g;
    let mut kh = r(72.0);
    let (navod, spat) = if pevne(true, true) + klavesnica(kh) <= dostupne {
        (true, true)
    } else if pevne(false, true) + klavesnica(kh) <= dostupne {
        (false, true)
    } else {
        (false, false)
    };
    let volne = dostupne - pevne(navod, spat);
    kh = kh.min((volne - 4.0 * g) / 5.0).max(st.text.velkost + r(12.0));
    let h = pevne(navod, spat) + klavesnica(kh);
    let w = sirka + 2.0 * p;
    let panel = Obdlznik::novy((W - w) / 2.0, ((H - h) / 2.0).max(st.okraj_y()), w, h);
    let x = panel.x + p;
    let nadpis = panel.y + p + st.nadpis.velkost;
    let mut y = nadpis;
    let navod_z = navod.then(|| {
        let z = y - orchidea_pismo::DOLE * st.nadpis.velkost
            + r(24.0)
            + (orchidea_pismo::HORE - 1.0) * st.text.velkost
            + st.text.velkost;
        y = z + rozstup_riadkov(st.text);
        z
    });
    let pole_y = y - orchidea_pismo::DOLE * if navod { st.text.velkost } else { st.nadpis.velkost } + r(28.0);
    let pole = Obdlznik::novy(x, pole_y, sirka, pole_h);
    let chyba = pole.y + pole.h + r(12.0) + (orchidea_pismo::HORE - 1.0) * st.text.velkost + st.text.velkost;
    let kl_y = pole.y + pole.h + r(12.0) + chyba_h + r(16.0);
    let klavesnica = Obdlznik::novy(x, kl_y, sirka, klavesnica(kh));
    let spat = spat.then(|| klavesnica.y + klavesnica.h + r(24.0) + st.popis.velkost);
    Rozlozenie {
        panel,
        p,
        nadpis,
        navod: navod_z,
        pole,
        chyba,
        klavesnica,
        jednotka: u,
        medzera: g,
        klaves_h: kh,
        spat,
    }
}

/// Zadanie jedného textu (pole a klávesnica).
#[derive(Clone)]
pub struct ZadanieTextu {
    stupnica: StupnicaTv,
    pole_def: Pole,
    roz: Rozlozenie,
    text: String,
    /// kľúč hlásenia chyby
    chyba: Option<&'static str>,
    /// zameraný rad a kláves v ňom
    zameranie: (usize, usize),
    strana: Strana,
    /// skryté pole: posledný znak je vidno do ďalšieho stlačenia
    posledny_viditelny: bool,
    /// „krok N z M“ vpravo od nadpisu
    krok: Option<(u8, u8)>,
    /// H68: najviac znakov (predvolene [`NAJDLHSIA`]; kľúč TMDB a token služby sú dlhšie)
    najdlhsia: usize,
}

impl fmt::Debug for ZadanieTextu {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ZadanieTextu")
            .field("pole", &self.pole_def.nadpis)
            .field("znakov", &self.text.chars().count())
            .field("chyba", &self.chyba)
            .field("zameranie", &self.zameranie)
            .finish()
    }
}

impl ZadanieTextu {
    /// Nové zadanie; `povodny` = text na úpravu (inak prázdne pole). Zameraný je kláves „1“.
    pub fn nove(st: StupnicaTv, pole: Pole, povodny: Option<&str>) -> ZadanieTextu {
        let text: String = povodny
            .unwrap_or_default()
            .chars()
            .filter(|&c| povolene(pole.klavesnica, c))
            .take(NAJDLHSIA)
            .collect();
        ZadanieTextu {
            stupnica: st,
            pole_def: pole,
            roz: rozloz(&st),
            text,
            chyba: None,
            zameranie: (0, 0),
            strana: Strana::Male,
            posledny_viditelny: false,
            krok: None,
            najdlhsia: NAJDLHSIA,
        }
    }

    /// H68: dlhšie pole (kľúč TMDB, token služby – najviac `n` znakov); text na úpravu sa skráti na `n`.
    pub fn s_najdlhsou(mut self, n: usize) -> ZadanieTextu {
        self.najdlhsia = n.max(1);
        self.text = self.text.chars().take(self.najdlhsia).collect();
        self
    }

    /// Ukáže „N / M“ vpravo od nadpisu (keď sa zmestí).
    pub fn s_krokom(mut self, n: u8, z: u8) -> ZadanieTextu {
        self.krok = Some((n, z));
        self
    }

    pub fn stupnica(&self) -> &StupnicaTv {
        &self.stupnica
    }

    pub fn pole(&self) -> &Pole {
        &self.pole_def
    }

    /// Počet znakov v poli (text sám sa navonok neukazuje okrem obrazovky a odozvy Hotovo).
    pub fn dlzka(&self) -> usize {
        self.text.chars().count()
    }

    pub fn ukazuje_chybu(&self) -> bool {
        self.chyba.is_some()
    }

    /// Text poľa (len pre obrazovky balíka – navonok ide len cez odozvu Hotovo).
    pub(crate) fn hodnota(&self) -> &str {
        &self.text
    }

    /// Sú na klávesnici veľké písmená?
    pub fn velke_pismena(&self) -> bool {
        self.strana == Strana::Velke
    }

    /// Je na klávesnici strana znakov?
    pub fn strana_znakov(&self) -> bool {
        self.strana == Strana::Znaky
    }

    /// Text, ako je v poli na obrazovke (skryté pole: body a posledný znak).
    pub fn zobrazeny_text(&self) -> String {
        if !self.pole_def.skryte {
            return self.text.clone();
        }
        let n = self.text.chars().count();
        let mut s: String = "•".repeat(n.saturating_sub(usize::from(self.posledny_viditelny)));
        if self.posledny_viditelny
            && let Some(c) = self.text.chars().last()
        {
            s.push(c);
        }
        s
    }

    fn rady(&self) -> Vec<Vec<(Klavesa, usize)>> {
        // H420: zvolené rozloženie klávesnice (hostiteľ ho nastaví pri štarte – jazyk je len náhradný)
        let r = crate::klavesnica::rozlozenie(Jazyk::default());
        rady(self.pole_def.klavesnica, self.strana, !crate::klavesnica::qwerty(r))
    }

    /// Obdĺžnik klávesu `(rad, poradie)` na obrazovke.
    pub fn klaves(&self, rad: usize, i: usize) -> Option<Obdlznik> {
        let rady = self.rady();
        let r = rady.get(rad)?;
        r.get(i)?;
        let ro = &self.roz;
        let od: usize = r[..i].iter().map(|(_, s)| s).sum();
        let s = r[i].1 as f32;
        let x = ro.klavesnica.x + od as f32 * (ro.jednotka + ro.medzera);
        let y = ro.klavesnica.y + rad as f32 * (ro.klaves_h + ro.medzera);
        Some(Obdlznik::novy(x, y, s * ro.jednotka + (s - 1.0) * ro.medzera, ro.klaves_h))
    }

    /// Zameraný kláves (rad, poradie).
    pub fn zameranie(&self) -> (usize, usize) {
        self.zameranie
    }

    /// Počet klávesov v radoch (na práve ukázanej strane).
    pub fn pocty_klaves(&self) -> Vec<usize> {
        self.rady().iter().map(|r| r.len()).collect()
    }

    fn oblast_pola(&self) -> Obdlznik {
        let ro = &self.roz;
        let d = 16.0;
        Obdlznik::novy(
            ro.pole.x - d,
            ro.pole.y - d,
            ro.pole.w + 2.0 * d,
            ro.chyba + 24.0 - ro.pole.y + 2.0 * d,
        )
    }

    fn oblast_klavesu(&self, z: (usize, usize)) -> Obdlznik {
        let o = self.klaves(z.0, z.1).unwrap_or(self.roz.klavesnica);
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    fn oblast_klavesnice(&self) -> Obdlznik {
        let o = self.roz.klavesnica;
        let d = 16.0;
        Obdlznik::novy(o.x - d, o.y - d, o.w + 2.0 * d, o.h + 2.0 * d)
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostZadania) -> OdozvaZadania {
        match u {
            UdalostZadania::Chyba(kl) => {
                if self.chyba == Some(kl) {
                    return OdozvaZadania::Nic;
                }
                self.chyba = Some(kl);
                OdozvaZadania::Prekresli(self.oblast_pola())
            }
            UdalostZadania::Kluc(k) => {
                // skrytý posledný znak sa skryje pri ďalšom stlačení
                let skry = self.posledny_viditelny;
                self.posledny_viditelny = false;
                let o = self.kluc(k);
                if skry { spoj(o, OdozvaZadania::Prekresli(self.oblast_pola())) } else { o }
            }
        }
    }

    /// Zmena textu: prekreslí sa pole (a riadok chyby, ktorý sa zmaže).
    fn zmen(&mut self, f: impl FnOnce(&mut String) -> bool) -> OdozvaZadania {
        if !f(&mut self.text) {
            return OdozvaZadania::Nic;
        }
        self.chyba = None;
        OdozvaZadania::Prekresli(self.oblast_pola())
    }

    fn pridaj(&mut self, s: &str) -> OdozvaZadania {
        let druh = self.pole_def.klavesnica;
        let najdlhsia = self.najdlhsia;
        let o = self.zmen(|t| {
            let pred = t.chars().count();
            t.extend(s.chars().filter(|&c| povolene(druh, c)).take(najdlhsia.saturating_sub(pred)));
            t.chars().count() != pred
        });
        if o != OdozvaZadania::Nic && self.pole_def.skryte {
            self.posledny_viditelny = true;
        }
        o
    }

    fn zmaz(&mut self) -> OdozvaZadania {
        self.zmen(|t| t.pop().is_some())
    }

    fn presun(&mut self, nove: (usize, usize)) -> OdozvaZadania {
        let stara = self.oblast_klavesu(self.zameranie);
        self.zameranie = nove;
        OdozvaZadania::Prekresli(stara.spoj(&self.oblast_klavesu(nove)))
    }

    fn hotovo(&self) -> OdozvaZadania {
        let t =
            if self.pole_def.klavesnica == DruhKlavesnice::Adresa { self.text.trim() } else { &self.text };
        // H190 D3: povinné pole len z medzier sa nepotvrdí (meno zoznamu)
        if t.trim().is_empty() && self.pole_def.povinne {
            OdozvaZadania::Nic
        } else {
            OdozvaZadania::Hotovo(t.to_string())
        }
    }

    fn kluc(&mut self, k: Kluc) -> OdozvaZadania {
        let rady = self.rady();
        let (r, i) = self.zameranie;
        match k {
            // H420: ľavý Alt + Shift na USB klávesnici – textová klávesnica prekreslí QWERTZ/QWERTY
            Kluc::Rozlozenie if self.pole_def.klavesnica == DruhKlavesnice::Text => {
                OdozvaZadania::Prekresli(self.oblast_klavesnice())
            }
            Kluc::Vlavo if i > 0 => self.presun((r, i - 1)),
            Kluc::Vpravo if i + 1 < rady[r].len() => self.presun((r, i + 1)),
            Kluc::Hore | Kluc::Dole => {
                let nr =
                    if k == Kluc::Hore { r.checked_sub(1) } else { Some(r + 1).filter(|&x| x < rady.len()) };
                let Some(nr) = nr else { return OdozvaZadania::Nic };
                // kláves najbližší stredu zameraného
                let stred = self.klaves(r, i).map_or(0.0, |o| o.x + o.w / 2.0);
                let ni = (0..rady[nr].len())
                    .min_by(|&a, &b| {
                        let d = |j: usize| {
                            self.klaves(nr, j).map_or(f32::MAX, |o| (o.x + o.w / 2.0 - stred).abs())
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap_or(0);
                self.presun((nr, ni))
            }
            Kluc::Ok => match rady[r][i].0 {
                Klavesa::Znak(c) => self.pridaj(&c.to_string()),
                Klavesa::Vloz(s) => self.pridaj(s),
                Klavesa::Medzera => self.pridaj(" "),
                Klavesa::Zmaz => self.zmaz(),
                Klavesa::Hotovo => self.hotovo(),
                Klavesa::Strana(s) => {
                    self.strana = s;
                    // zameranie ostane (spodný rad má na každej strane 4 klávesy)
                    let n = self.rady()[r].len();
                    self.zameranie = (r, i.min(n - 1));
                    OdozvaZadania::Prekresli(self.oblast_klavesnice())
                }
            },
            Kluc::Znak(c) => {
                // písanie z klávesnice alebo číslic ovládača: zameranie skočí na potvrdenie (Enter = OK potvrdí)
                let a = self.pridaj(&c.to_string());
                if a == OdozvaZadania::Nic {
                    return a;
                }
                let hotovo = (rady.len() - 1, rady[rady.len() - 1].len() - 1);
                if self.zameranie != hotovo {
                    let b = self.presun(hotovo);
                    return spoj(a, b);
                }
                a
            }
            Kluc::Cislica(d) if d <= 9 => self.pridaj(&char::from(b'0' + d).to_string()),
            Kluc::Zmaz => self.zmaz(),
            Kluc::Spat => OdozvaZadania::Spat,
            _ => OdozvaZadania::Nic,
        }
    }

    /// Nakreslí obrazovku v mierke `mierka`.
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let ro = &self.roz;
        let pd = &self.pole_def;
        let mut k = Kreslic::novy(W, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let pn = ro.panel;
        prvky_tv::panel(&mut k, t, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let x = pn.x + ro.p;
        let sirka = ro.pole.w;
        let nadpis = texty::text(j, pd.nadpis);
        k.text(nadpis, x, ro.nadpis, st.nadpis, t.text);
        if let Some((n, z)) = self.krok {
            let kr = format!("{n} / {z}");
            let wk = k.sirka(&kr, st.text);
            if k.sirka(nadpis, st.nadpis) + r(32.0) + wk <= sirka {
                k.text(&kr, x + sirka - wk, ro.nadpis, st.text, t.text_druhy);
            }
        }
        if let (Some(z), Some(navod)) = (ro.navod, pd.navod) {
            // návod: dva riadky textu, inak menším písmom; keď sa nezmestí ani tak, vynechá sa
            let navod = texty::text(j, navod);
            for rez in [st.text, st.popis] {
                let riadky = prvky_tv::zalom(&k, navod, sirka, rez);
                if riadky.len() <= 2 {
                    let mut y = z;
                    for riadok in riadky {
                        k.text(&riadok, x, y, rez, t.text_druhy);
                        y += rozstup_riadkov(rez);
                    }
                    break;
                }
            }
        }
        // pole: okraj, text (pri dlhom koniec s výpustkou na začiatku), kurzor
        let po = ro.pole;
        let rp = r(12.0);
        k.obdlznik(po.x, po.y, po.w, po.h, rp, if self.chyba.is_some() { t.chyba } else { t.okraj_silny });
        k.obdlznik(po.x + 2.0, po.y + 2.0, po.w - 4.0, po.h - 4.0, rp - 2.0, t.plocha);
        let vnutri = po.w - 2.0 * r(20.0) - r(8.0);
        let z = zakladna_v_strede(po.y, po.h, st.text);
        let tx = po.x + r(20.0);
        if self.text.is_empty() {
            k.obdlznik(tx, z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
            if let Some(n) = pd.napoveda {
                k.text(texty::text(j, n), tx + r(10.0), z, st.text, t.text_druhy);
            }
        } else {
            let zobraz = koniec_textu(&k, &self.zobrazeny_text(), vnutri, st.text);
            let w = k.sirka(&zobraz, st.text);
            k.text(&zobraz, tx, z, st.text, t.text);
            k.obdlznik(tx + w + r(4.0), z - st.text.velkost * 1.1, 3.0, st.text.velkost * 1.3, 0.0, t.akcent);
        }
        if let Some(ch) = self.chyba {
            // hlásenie v šírke poľa: textom, inak menším písmom
            let h = texty::text(j, ch);
            if let Some(rez) = [st.text, st.popis].into_iter().find(|&rz| k.sirka(h, rz) <= sirka) {
                k.text(h, x, ro.chyba, rez, t.chyba);
            }
        }
        // klávesnica
        for (ri, rad) in self.rady().iter().enumerate() {
            for (i, (kl, _)) in rad.iter().enumerate() {
                let Some(o) = self.klaves(ri, i) else { continue };
                let zamerany = self.zameranie == (ri, i);
                let hlavny = *kl == Klavesa::Hotovo;
                let fill = if zamerany {
                    zmiesaj(t.plocha_vyssia, t.akcent, 70)
                } else if hlavny {
                    zmiesaj(t.plocha_vyssia, t.akcent, 30)
                } else {
                    t.plocha_vyssia
                };
                let rk = r(12.0);
                k.obdlznik(o.x, o.y, o.w, o.h, rk, fill);
                let popis = popis_klavesu(*kl, j, pd);
                // popis klávesu: text, keď sa nezmestí (na šírku, alebo dolný ťah písmena na výšku), menším písmom
                let vyska_ok = |rz: Rez| rz.velkost * (1.0 - 2.0 * orchidea_pismo::DOLE) <= o.h - r(8.0);
                let rez = if k.sirka(&popis, st.text) <= o.w - r(16.0) && vyska_ok(st.text) {
                    st.text
                } else {
                    st.popis
                };
                if k.sirka(&popis, rez) <= o.w - r(8.0) {
                    k.text_v_strede(&popis, o.x, o.w, zakladna_v_strede(o.y, o.h, rez), rez, t.text);
                }
                if zamerany {
                    prvky_tv::zameranie(&mut k, t, o.x, o.y, o.w, o.h, rk);
                }
            }
        }
        if let Some(z) = ro.spat {
            k.text_v_strede(texty::text(j, pd.spat), x, sirka, z, st.popis, t.text_druhy);
        }
        k
    }
}

/// Počet klávesov v radoch klávesnice (prvá strana).
pub(crate) fn pocty_klaves(druh: DruhKlavesnice) -> Vec<usize> {
    rady(druh, Strana::Male, false).iter().map(|r| r.len()).collect()
}

fn popis_klavesu(kl: Klavesa, j: Jazyk, pd: &Pole) -> String {
    match kl {
        Klavesa::Znak(c) => c.to_string(),
        Klavesa::Vloz(s) => s.to_string(),
        Klavesa::Medzera => texty::text(j, "zadanie.medzera").to_string(),
        Klavesa::Strana(Strana::Male) => "abc".into(),
        Klavesa::Strana(Strana::Velke) => "ABC".into(),
        Klavesa::Strana(Strana::Znaky) => "!#%".into(),
        Klavesa::Zmaz => texty::text(j, "s3.adresa.zmazat").to_string(),
        Klavesa::Hotovo => texty::text(j, pd.potvrdit).to_string(),
    }
}

/// Povolený znak: adresa – tlačiteľný ASCII bez medzery; text – všetko okrem riadiacich znakov.
fn povolene(druh: DruhKlavesnice, c: char) -> bool {
    match druh {
        DruhKlavesnice::Adresa => c.is_ascii_graphic(),
        DruhKlavesnice::Text => !c.is_control(),
    }
}

/// Koniec textu, ktorý sa zmestí do šírky `w` (s výpustkou na začiatku, keď sa nezmestí celý).
fn koniec_textu(k: &Kreslic, t: &str, w: f32, rez: Rez) -> String {
    if k.sirka(t, rez) <= w {
        return t.to_string();
    }
    let znaky: Vec<char> = t.chars().collect();
    for od in 1..znaky.len() {
        let s: String = std::iter::once('…').chain(znaky[od..].iter().copied()).collect();
        if k.sirka(&s, rez) <= w {
            return s;
        }
    }
    "…".into()
}

/// Spojí dve odozvy prekreslenia.
fn spoj(a: OdozvaZadania, b: OdozvaZadania) -> OdozvaZadania {
    match (a, b) {
        (OdozvaZadania::Prekresli(x), OdozvaZadania::Prekresli(y)) => OdozvaZadania::Prekresli(x.spoj(&y)),
        (OdozvaZadania::Nic, b) => b,
        (a, _) => a,
    }
}
