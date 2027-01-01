//! **H477 – obrazovka „Nahlásiť problém“** (Nastavenia → Systém; vlákno A namiesto C, 27. 12. 2026 – vlastník
//! 25. 12. 21:54–22:57). Tri kroky:
//!
//! 1. **Kategória** – Zvuk · Obraz · IPTV · Kinovňa · Ovládanie · Iné (mriežka 3 × 2);
//! 2. **Text** – ovládačom (číslice ako na telefóne, `pisanie::T9`; ◀ zmaže znak), **USB klávesnicou** alebo **v mobile**:
//!    vpravo kód QR s adresou krabičky v domácej sieti a jednorazovým kódom (server beží len kým je obrazovka
//!    otvorená, najviac 10 min) – mobil pošle kategóriu, text a voliteľne **fotku**;
//! 3. **Náhľad pred odoslaním** – kategória, text, zmenšená fotka (z mobilu) a veta o technickom výťahu; Odoslať ·
//!    Upraviť · Bez fotky.
//!
//! Obrazovka nič neodosiela ani neukladá – len vráti príkaz hostiteľovi ([`PrikazProblemu`]); hostiteľ (KLÍČ,
//! `tv_obrazovka/nahlasit.rs`) uloží hlásenie na kľúč a správca systému ho doručí len do zberača vlastníka. Žiadny
//! časovač (chladný systém) – zostávajúce minúty kódu posiela hostiteľ. Vzhľad doladí vlákno C (značka `H477`).

use crate::kreslenie::Vzhlad;
use crate::navigacia::Obdlznik;
use crate::pisanie::{Druh, T9, ZnakT9, znaky_cislice};
use crate::s3::detail::skrat;
use crate::texty::Jazyk;
use crate::udalosti::Kluc;
use orchidea_formaty::qr::{KodQr, Uroven, zakoduj};
use orchidea_pismo::{Farba, zmiesaj};
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};
use std::time::Instant;

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Najdlhší text (znaky) – ako `sklenik_korene::problem::NAJVIAC_TEXT_ZNAKOV`.
pub const NAJVIAC_ZNAKOV: usize = 2000;

/// Kategórie: slovo do hlásenia a texty (cs, sk, en).
pub const KATEGORIE: [(&str, [&str; 3]); 6] = [
    ("zvuk", ["Zvuk", "Zvuk", "Sound"]),
    ("obraz", ["Obraz", "Obraz", "Picture"]),
    ("iptv", ["IPTV", "IPTV", "IPTV"]),
    ("kinovna", ["Kinovna", "Kinovna", "Kinovna"]),
    ("ovladanie", ["Ovládání", "Ovládanie", "Controls"]),
    ("ine", ["Jiné", "Iné", "Other"]),
];

/// Text v jazyku obrazovky (cs, sk, en).
fn t(j: Jazyk, cs: &'static str, sk: &'static str, en: &'static str) -> &'static str {
    match j {
        Jazyk::Cs => cs,
        Jazyk::Sk => sk,
        Jazyk::En => en,
    }
}

/// Názov kategórie č. `i` v jazyku `j`.
pub fn nazov_kategorie(j: Jazyk, i: usize) -> &'static str {
    let n = &KATEGORIE[i.min(KATEGORIE.len() - 1)].1;
    t(j, n[0], n[1], n[2])
}

/// Index kategórie podľa slova (`None` = neznáma).
pub fn kategoria_zo_slova(s: &str) -> Option<usize> {
    KATEGORIE.iter().position(|(k, _)| *k == s)
}

/// Krok obrazovky.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Krok {
    Kategoria,
    Text,
    Nahlad,
    /// hostiteľ hlásenie uložil (`true`) alebo nie
    Hotovo(bool),
}

/// Stav stránky v mobile (od hostiteľa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StavMobilu {
    Spustam,
    Caka,
    ZlyKod(u32),
    Vyprsal,
    Zablokovane,
    BezSiete,
}

/// Udalosť od hostiteľa.
#[derive(Debug, Clone, PartialEq)]
pub enum UdalostProblemu {
    /// stránka pre mobil beží: adresa, kód, platnosť v minútach
    Kod {
        adresa: String,
        kod: String,
        minut: u32,
    },
    Mobil(StavMobilu),
    Minut(u32),
    /// mobil poslal kategóriu (slovo) a text
    ZMobilu {
        kategoria: Option<String>,
        text: String,
    },
    /// zmenšená fotka z mobilu na náhľad (body 0xRRGGBB, šírka, výška, veľkosť v hlásení v kB)
    Fotka {
        body: Vec<Farba>,
        w: usize,
        h: usize,
        kb: u32,
    },
    /// fotka odmietnutá (nie JPEG/PNG, priveľká, poškodená)
    FotkaZla,
    /// hostiteľ hlásenie uložil (`true`) / nepodarilo sa
    Ulozene(bool),
    Kluc(Kluc, Instant),
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazProblemu {
    /// uložiť a doručiť hlásenie (kategória – slovo, text, s fotkou?)
    Odoslat {
        kategoria: &'static str,
        text: String,
        s_fotkou: bool,
    },
    NovyKod,
    Zavriet,
}

/// Odozva obrazovky.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaProblemu {
    pub prikaz: Option<PrikazProblemu>,
    pub prekresli: bool,
}

impl OdozvaProblemu {
    fn kresli() -> Self {
        OdozvaProblemu { prikaz: None, prekresli: true }
    }
    fn prikaz(p: PrikazProblemu) -> Self {
        OdozvaProblemu { prikaz: Some(p), prekresli: true }
    }
}

/// Zameranie v kroku Text a Náhľad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ciel {
    Pole,
    Tlacidlo(usize),
}

/// Obrazovka **Nahlásiť problém**.
#[derive(Debug, Clone)]
pub struct ObrazovkaProblemu {
    stupnica: StupnicaTv,
    jazyk: Jazyk,
    krok: Krok,
    kategoria: usize,
    text: String,
    t9: T9,
    ciel: Ciel,
    adresa: Option<String>,
    kod: Option<String>,
    qr: Option<KodQr>,
    minut: u32,
    mobil: StavMobilu,
    fotka: Option<(Vec<Farba>, usize, usize, u32)>,
    fotka_zla: bool,
}

impl ObrazovkaProblemu {
    pub fn nova(st: StupnicaTv, jazyk: Jazyk) -> ObrazovkaProblemu {
        ObrazovkaProblemu {
            stupnica: st,
            jazyk,
            krok: Krok::Kategoria,
            kategoria: 0,
            text: String::new(),
            t9: T9::default(),
            ciel: Ciel::Pole,
            adresa: None,
            kod: None,
            qr: None,
            minut: 0,
            mobil: StavMobilu::Spustam,
            fotka: None,
            fotka_zla: false,
        }
    }

    pub fn krok(&self) -> Krok {
        self.krok
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn kategoria(&self) -> &'static str {
        KATEGORIE[self.kategoria].0
    }

    pub fn ma_fotku(&self) -> bool {
        self.fotka.is_some()
    }

    pub fn qr(&self) -> Option<&KodQr> {
        self.qr.as_ref()
    }

    /// Tlačidlá kroku (slovo, text).
    fn tlacidla(&self) -> Vec<(&'static str, &'static str)> {
        let j = self.jazyk;
        match self.krok {
            Krok::Kategoria => vec![],
            Krok::Text => vec![
                ("dalej", t(j, "Pokračovat", "Pokračovať", "Continue")),
                ("spat", t(j, "Zpět", "Späť", "Back")),
            ],
            Krok::Nahlad => {
                let mut v = vec![
                    ("odoslat", t(j, "Odeslat", "Odoslať", "Send")),
                    ("upravit", t(j, "Upravit", "Upraviť", "Edit")),
                ];
                if self.fotka.is_some() {
                    v.push(("bez_fotky", t(j, "Bez fotky", "Bez fotky", "Without photo")));
                }
                v
            }
            Krok::Hotovo(_) => vec![("ok", "OK")],
        }
    }

    fn pis(&mut self, c: char) {
        if self.text.chars().count() < NAJVIAC_ZNAKOV {
            self.text.push(c);
        }
    }

    /// Odozva na udalosť.
    pub fn udalost(&mut self, u: UdalostProblemu) -> OdozvaProblemu {
        match u {
            UdalostProblemu::Kod { adresa, kod, minut } => {
                let cislice: String = kod.chars().filter(char::is_ascii_digit).collect();
                let obsah = format!("{}/#k={cislice}", adresa.trim_end_matches('/'));
                // úroveň M – adresa s kódom je malá verzia (veľké moduly na TV)
                self.qr = zakoduj(obsah.as_bytes(), Uroven::M).ok();
                self.adresa = Some(adresa);
                self.kod = Some(kod);
                self.minut = minut;
                self.mobil = StavMobilu::Caka;
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::Mobil(s) => {
                self.mobil = s;
                if !matches!(s, StavMobilu::Caka | StavMobilu::ZlyKod(_)) {
                    (self.adresa, self.kod, self.qr) = (None, None, None);
                }
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::Minut(m) => {
                let zmena = m != self.minut;
                self.minut = m;
                OdozvaProblemu { prikaz: None, prekresli: zmena && self.krok == Krok::Text }
            }
            UdalostProblemu::ZMobilu { kategoria, text } => {
                if let Some(i) = kategoria.as_deref().and_then(kategoria_zo_slova) {
                    self.kategoria = i;
                }
                self.text =
                    text.chars().filter(|c| *c == '\n' || !c.is_control()).take(NAJVIAC_ZNAKOV).collect();
                if matches!(self.krok, Krok::Kategoria | Krok::Text) {
                    self.krok = Krok::Nahlad;
                    self.ciel = Ciel::Tlacidlo(0);
                }
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::Fotka { body, w, h, kb } => {
                self.fotka = (w > 0 && h > 0 && body.len() == w * h).then_some((body, w, h, kb));
                self.fotka_zla = false;
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::FotkaZla => {
                self.fotka_zla = true;
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::Ulozene(ok) => {
                self.krok = Krok::Hotovo(ok);
                self.ciel = Ciel::Tlacidlo(0);
                OdozvaProblemu::kresli()
            }
            UdalostProblemu::Kluc(k, teraz) => self.kluc(k, teraz),
        }
    }

    fn kluc(&mut self, k: Kluc, teraz: Instant) -> OdozvaProblemu {
        if matches!(k, Kluc::Domov) {
            return OdozvaProblemu::prikaz(PrikazProblemu::Zavriet);
        }
        match self.krok {
            Krok::Kategoria => match k {
                Kluc::Vlavo => {
                    self.kategoria = (self.kategoria + 5) % 6;
                    OdozvaProblemu::kresli()
                }
                Kluc::Vpravo => {
                    self.kategoria = (self.kategoria + 1) % 6;
                    OdozvaProblemu::kresli()
                }
                Kluc::Hore | Kluc::Dole => {
                    self.kategoria = (self.kategoria + 3) % 6;
                    OdozvaProblemu::kresli()
                }
                Kluc::Ok => {
                    self.krok = Krok::Text;
                    self.ciel = Ciel::Pole;
                    OdozvaProblemu::kresli()
                }
                Kluc::Spat => OdozvaProblemu::prikaz(PrikazProblemu::Zavriet),
                _ => OdozvaProblemu::default(),
            },
            Krok::Text => self.kluc_textu(k, teraz),
            Krok::Nahlad => {
                let n = self.tlacidla().len();
                match (k, self.ciel) {
                    (Kluc::Vlavo | Kluc::Hore, Ciel::Tlacidlo(i)) => {
                        self.ciel = Ciel::Tlacidlo((i + n - 1) % n);
                        OdozvaProblemu::kresli()
                    }
                    (Kluc::Vpravo | Kluc::Dole, Ciel::Tlacidlo(i)) => {
                        self.ciel = Ciel::Tlacidlo((i + 1) % n);
                        OdozvaProblemu::kresli()
                    }
                    (Kluc::Ok, Ciel::Tlacidlo(i)) => match self.tlacidla().get(i).map(|x| x.0) {
                        Some("odoslat") => OdozvaProblemu::prikaz(PrikazProblemu::Odoslat {
                            kategoria: self.kategoria(),
                            text: self.text.trim().to_string(),
                            s_fotkou: self.fotka.is_some(),
                        }),
                        Some("bez_fotky") => {
                            self.fotka = None;
                            self.ciel = Ciel::Tlacidlo(0);
                            OdozvaProblemu::kresli()
                        }
                        _ => {
                            self.krok = Krok::Text;
                            self.ciel = Ciel::Pole;
                            OdozvaProblemu::kresli()
                        }
                    },
                    (Kluc::Spat, _) => {
                        self.krok = Krok::Text;
                        self.ciel = Ciel::Pole;
                        OdozvaProblemu::kresli()
                    }
                    _ => OdozvaProblemu::default(),
                }
            }
            Krok::Hotovo(_) => match k {
                Kluc::Ok | Kluc::Spat => OdozvaProblemu::prikaz(PrikazProblemu::Zavriet),
                _ => OdozvaProblemu::default(),
            },
        }
    }

    fn kluc_textu(&mut self, k: Kluc, teraz: Instant) -> OdozvaProblemu {
        if !matches!(k, Kluc::Cislica(_)) {
            self.t9.zabudni();
        }
        match (k, self.ciel) {
            (Kluc::Cislica(d), Ciel::Pole) => {
                let r = crate::klavesnica::rozlozenie(self.jazyk);
                match self.t9.stlac(d, znaky_cislice(d, Druh::Text, r), teraz) {
                    Some(ZnakT9::Pridaj(c)) => self.pis(c),
                    Some(ZnakT9::Nahrad(c)) => {
                        self.text.pop();
                        self.text.push(c);
                    }
                    None => return OdozvaProblemu::default(),
                }
                OdozvaProblemu::kresli()
            }
            (Kluc::Znak(c), _) => {
                self.ciel = Ciel::Pole;
                self.pis(c);
                OdozvaProblemu::kresli()
            }
            (Kluc::Zmaz | Kluc::Vlavo, Ciel::Pole) => {
                self.text.pop();
                OdozvaProblemu::kresli()
            }
            (Kluc::Dole | Kluc::Ok, Ciel::Pole) => {
                self.ciel = Ciel::Tlacidlo(0);
                OdozvaProblemu::kresli()
            }
            (Kluc::Hore, Ciel::Tlacidlo(_)) => {
                self.ciel = Ciel::Pole;
                OdozvaProblemu::kresli()
            }
            (Kluc::Vlavo | Kluc::Vpravo, Ciel::Tlacidlo(i)) => {
                self.ciel = Ciel::Tlacidlo(1 - i.min(1));
                OdozvaProblemu::kresli()
            }
            (Kluc::Ok, Ciel::Tlacidlo(0)) => {
                self.krok = Krok::Nahlad;
                self.ciel = Ciel::Tlacidlo(0);
                OdozvaProblemu::kresli()
            }
            (Kluc::Ok, Ciel::Tlacidlo(_)) | (Kluc::Spat, _) => {
                self.krok = Krok::Kategoria;
                OdozvaProblemu::kresli()
            }
            _ => OdozvaProblemu::default(),
        }
    }

    // ------------------------------------------------------------------------------------------ kreslenie

    /// Nakreslí obrazovku v mierke `mierka` (1 = 1920 × 1080).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (tm, st, j) = (v.tema, &self.stupnica, v.jazyk);
        let r = |b: f32| st.rozmer(b);
        let mut k = Kreslic::novy(W, H, mierka, tm.okolie);
        prvky_tv::pozadie_domova(&mut k, tm, PozadieDomova::Farebne, None, st.okraje);
        let pw = r(1600.0).min(W - 2.0 * st.okraj_x());
        let ph = r(880.0).min(H - 2.0 * st.okraj_y());
        let pn = Obdlznik::novy((W - pw) / 2.0, (H - ph) / 2.0, pw, ph);
        let p = r(48.0).min(64.0);
        prvky_tv::panel(&mut k, tm, pn.x, pn.y, pn.w, pn.h, None, st.text);
        let nadpis = t(j, "Nahlásit problém", "Nahlásiť problém", "Report a problem");
        k.text(
            &skrat(&k, nadpis, pn.w - 2.0 * p, st.nadpis),
            pn.x + p,
            pn.y + p + st.nadpis.velkost,
            st.nadpis,
            tm.text,
        );
        let hore = pn.y + p + 1.4 * st.nadpis.velkost + r(24.0);
        let th = r(72.0).max(1.32 * st.text.velkost + r(16.0));
        let dole = pn.y + pn.h - p - th - r(24.0);
        let obsah = Obdlznik::novy(pn.x + p, hore, pn.w - 2.0 * p, dole - hore);
        // zalomený text do šírky `w` najviac `n` riadkov od `y`; vráti ďalšie y
        let odsek = |k: &mut Kreslic, text: &str, x: f32, y: f32, w: f32, n: usize, rez, farba| -> f32 {
            let mut y = y;
            for riadok in prvky_tv::zalom(k, text, w, rez).into_iter().take(n) {
                let riadok = skrat(k, &riadok, w, rez);
                k.text(&riadok, x, y, rez, farba);
                y += rozstup_riadkov(rez);
            }
            y
        };
        match self.krok {
            Krok::Kategoria => {
                let otazka =
                    t(j, "Čeho se problém týká?", "Čoho sa problém týka?", "What is the problem about?");
                let y =
                    odsek(&mut k, otazka, obsah.x, obsah.y + st.text.velkost, obsah.w, 2, st.text, tm.text);
                let medzera = r(32.0);
                let bw = (obsah.w - 2.0 * medzera) / 3.0;
                let bh = r(150.0).min((obsah.y + obsah.h - y - medzera) / 2.0);
                for i in 0..6 {
                    let (x, yy) = (
                        obsah.x + (i % 3) as f32 * (bw + medzera),
                        y + r(16.0) + (i / 3) as f32 * (bh + medzera),
                    );
                    let zamerane = i == self.kategoria;
                    let fill =
                        if zamerane { zmiesaj(tm.plocha_vyssia, tm.akcent, 70) } else { tm.plocha_vyssia };
                    k.obdlznik(x, yy, bw, bh, r(20.0), fill);
                    let nazov = nazov_kategorie(j, i);
                    k.text_v_strede(
                        &skrat(&k, nazov, bw - r(24.0), st.nadpis),
                        x,
                        bw,
                        zakladna_v_strede(yy, bh, st.nadpis),
                        st.nadpis,
                        tm.text,
                    );
                    if zamerane {
                        prvky_tv::zameranie(&mut k, tm, x, yy, bw, bh, r(20.0));
                    }
                }
            }
            Krok::Text => {
                let qr_w = r(400.0).min(obsah.w * 0.34).min(obsah.h - 3.0 * rozstup_riadkov(st.popis));
                let lavy_w = obsah.w - qr_w - r(48.0);
                let kat = format!(
                    "{}: {}",
                    t(j, "Kategorie", "Kategória", "Category"),
                    nazov_kategorie(j, self.kategoria)
                );
                let mut y = odsek(
                    &mut k,
                    &kat,
                    obsah.x,
                    obsah.y + st.popis.velkost,
                    lavy_w,
                    1,
                    st.popis,
                    tm.text_druhy,
                );
                // pole textu
                let pole_h =
                    (obsah.y + obsah.h - y - 2.0 * rozstup_riadkov(st.popis) - r(16.0)).max(r(120.0));
                let pole = Obdlznik::novy(obsah.x, y, lavy_w, pole_h);
                k.obdlznik(pole.x, pole.y, pole.w, pole.h, r(16.0), tm.plocha_vyssia);
                let zobraz = if self.text.is_empty() {
                    t(j, "Popište problém…", "Popíšte problém…", "Describe the problem…").to_string()
                } else {
                    format!("{}▏", self.text)
                };
                let farba = if self.text.is_empty() { tm.text_druhy } else { tm.text };
                let riadkov = ((pole.h - r(24.0)) / rozstup_riadkov(st.text)).max(1.0) as usize;
                let zalomene = prvky_tv::zalom(&k, &zobraz.replace('\n', " "), pole.w - r(32.0), st.text);
                // posledné riadky (kurzor na konci textu ostane viditeľný)
                let od = zalomene.len().saturating_sub(riadkov);
                let mut yy = pole.y + r(12.0) + st.text.velkost;
                for riadok in &zalomene[od..] {
                    k.text(
                        &skrat(&k, riadok, pole.w - r(32.0), st.text),
                        pole.x + r(16.0),
                        yy,
                        st.text,
                        farba,
                    );
                    yy += rozstup_riadkov(st.text);
                }
                if self.ciel == Ciel::Pole {
                    prvky_tv::zameranie(&mut k, tm, pole.x, pole.y, pole.w, pole.h, r(16.0));
                }
                y = pole.y + pole.h + r(8.0) + st.popis.velkost;
                let rada = t(
                    j,
                    "Pište číslicemi ovladače (jako na telefonu) nebo USB klávesnicí · ◀ smaže znak",
                    "Píšte číslicami ovládača (ako na telefóne) alebo USB klávesnicou · ◀ zmaže znak",
                    "Type with the remote's digits (like a phone) or a USB keyboard · ◀ deletes",
                );
                odsek(&mut k, rada, obsah.x, y, lavy_w, 2, st.popis, tm.text_druhy);
                // vpravo mobil: QR a kód
                let qx = obsah.x + obsah.w - qr_w;
                let mut zq = obsah.y + st.popis.velkost;
                let nadpis_q = t(
                    j,
                    "Nebo v mobilu (i s fotkou):",
                    "Alebo v mobile (aj s fotkou):",
                    "Or on your phone (with a photo):",
                );
                zq = odsek(&mut k, nadpis_q, qx, zq, qr_w, 2, st.popis, tm.text);
                match (&self.qr, &self.kod) {
                    (Some(q), Some(kod)) => {
                        let s = qr_w.min(obsah.y + obsah.h - zq - 2.0 * rozstup_riadkov(st.popis));
                        crate::s3::prepojenie::kresli_qr(
                            &mut k,
                            q,
                            Obdlznik::novy(qx + (qr_w - s) / 2.0, zq, s, s),
                            mierka,
                        );
                        let mut z2 = zq + s + r(8.0) + st.popis.velkost;
                        let riadok = format!("{} {kod}", t(j, "Kód:", "Kód:", "Code:"));
                        k.text_v_strede(&skrat(&k, &riadok, qr_w, st.popis), qx, qr_w, z2, st.popis, tm.text);
                        z2 += rozstup_riadkov(st.popis);
                        let stav = match self.mobil {
                            StavMobilu::ZlyKod(n) => format!(
                                "{} {n}",
                                t(
                                    j,
                                    "Špatný kód – zbývá pokusů:",
                                    "Zlý kód – zostáva pokusov:",
                                    "Wrong code – tries left:"
                                )
                            ),
                            _ if self.minut > 0 => format!(
                                "{} {} min",
                                t(j, "Platí ještě", "Platí ešte", "Valid for"),
                                self.minut
                            ),
                            _ => String::new(),
                        };
                        k.text_v_strede(
                            &skrat(&k, &stav, qr_w, st.popis),
                            qx,
                            qr_w,
                            z2,
                            st.popis,
                            tm.text_druhy,
                        );
                    }
                    _ => {
                        let text = match self.mobil {
                            StavMobilu::BezSiete => t(
                                j,
                                "Krabička není v domácí síti – stránka pro mobil nejde.",
                                "Krabička nie je v domácej sieti – stránka pre mobil nejde.",
                                "The box is not on the home network – no phone page.",
                            ),
                            StavMobilu::Vyprsal | StavMobilu::Zablokovane => t(
                                j,
                                "Kód vypršel. Zavřete a otevřete znovu.",
                                "Kód vypršal. Zatvorte a otvorte znova.",
                                "The code expired. Close and open again.",
                            ),
                            _ => t(j, "Připravuji adresu…", "Pripravujem adresu…", "Preparing the address…"),
                        };
                        odsek(&mut k, text, qx, zq + st.popis.velkost, qr_w, 4, st.popis, tm.text_druhy);
                    }
                }
            }
            Krok::Nahlad => {
                let fotka_w = if self.fotka.is_some() { r(520.0).min(obsah.w * 0.4) } else { 0.0 };
                let lavy_w = obsah.w - if fotka_w > 0.0 { fotka_w + r(48.0) } else { 0.0 };
                let kat = format!(
                    "{}: {}",
                    t(j, "Kategorie", "Kategória", "Category"),
                    nazov_kategorie(j, self.kategoria)
                );
                let mut y = odsek(
                    &mut k,
                    &kat,
                    obsah.x,
                    obsah.y + st.text.velkost,
                    lavy_w,
                    1,
                    st.text,
                    tm.akcent_v_texte,
                );
                let text = if self.text.trim().is_empty() {
                    t(j, "(bez textu)", "(bez textu)", "(no text)").to_string()
                } else {
                    self.text.replace('\n', " ")
                };
                let zostava = ((obsah.y + obsah.h - y) / rozstup_riadkov(st.text) - 3.0).max(1.0) as usize;
                y = odsek(&mut k, &text, obsah.x, y + r(8.0), lavy_w, zostava, st.text, tm.text);
                let vytah = t(
                    j,
                    "Připojí se i technický výtah z krabičky (teploty, chyby, verze) – nikdy názvy filmů, stanic ani adresy.",
                    "Pripojí sa aj technický výťah z krabičky (teploty, chyby, verzia) – nikdy názvy filmov, staníc ani adresy.",
                    "A technical extract from the box is attached (temperatures, errors, version) – never film or channel names or addresses.",
                );
                y = odsek(&mut k, vytah, obsah.x, y + r(16.0), lavy_w, 3, st.popis, tm.text_druhy);
                if self.fotka_zla {
                    let zla = t(
                        j,
                        "Fotku nešlo přijmout (jen JPEG nebo PNG do 10 MB).",
                        "Fotku sa nepodarilo prijať (len JPEG alebo PNG do 10 MB).",
                        "The photo was not accepted (JPEG or PNG up to 10 MB only).",
                    );
                    odsek(&mut k, zla, obsah.x, y + r(8.0), lavy_w, 2, st.popis, tm.chyba);
                }
                if let Some((body, w, h, kb)) = &self.fotka {
                    let fx = obsah.x + obsah.w - fotka_w;
                    let fh =
                        (fotka_w * *h as f32 / *w as f32).min(obsah.h - rozstup_riadkov(st.popis) - r(8.0));
                    let fw = fh * *w as f32 / *h as f32;
                    k.obraz(body, *w, *h, fx + (fotka_w - fw) / 2.0, obsah.y, fw, fh, r(12.0));
                    let popis =
                        format!("{} · {kb} kB", t(j, "Fotka z mobilu", "Fotka z mobilu", "Photo from phone"));
                    k.text_v_strede(
                        &skrat(&k, &popis, fotka_w, st.popis),
                        fx,
                        fotka_w,
                        obsah.y + fh + r(8.0) + st.popis.velkost,
                        st.popis,
                        tm.text_druhy,
                    );
                }
            }
            Krok::Hotovo(ok) => {
                let text = if ok {
                    t(
                        j,
                        "Děkujeme. Hlášení je uložené a krabička ho pošle autorovi – doma přes sběrač, jinak šifrovaně, pokud jsou zapnutá hlášení chyb. Když to nepůjde, zůstane na klíči.",
                        "Ďakujeme. Hlásenie je uložené a krabička ho pošle autorovi – doma cez zberač, inak šifrovane, ak sú zapnuté hlásenia chýb. Keď to nepôjde, ostane na kľúči.",
                        "Thank you. The report is saved and the box will send it to the author – at home via the collector, otherwise encrypted if error reports are on. If that is not possible, it stays on the key.",
                    )
                } else {
                    t(
                        j,
                        "Hlášení se nepodařilo uložit na klíč. Zkuste to prosím znovu.",
                        "Hlásenie sa nepodarilo uložiť na kľúč. Skúste to prosím znova.",
                        "The report could not be saved to the key. Please try again.",
                    )
                };
                odsek(
                    &mut k,
                    text,
                    obsah.x,
                    obsah.y + st.text.velkost,
                    obsah.w,
                    6,
                    st.text,
                    if ok { tm.text } else { tm.chyba },
                );
            }
        }
        // tlačidlá
        let tl = self.tlacidla();
        let mut x = pn.x + p;
        for (i, (_, popis)) in tl.iter().enumerate() {
            let bw = r(320.0).max(k.sirka(popis, st.text) + r(48.0));
            let by = pn.y + pn.h - p - th;
            let zamerane = self.ciel == Ciel::Tlacidlo(i);
            let fill = if zamerane { zmiesaj(tm.plocha_vyssia, tm.akcent, 70) } else { tm.plocha_vyssia };
            k.obdlznik(x, by, bw, th, th / 2.0, fill);
            k.text_v_strede(popis, x, bw, zakladna_v_strede(by, th, st.text), st.text, tm.text);
            if zamerane {
                prvky_tv::zameranie(&mut k, tm, x, by, bw, th, th / 2.0);
            }
            x += bw + r(24.0);
        }
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn obrazovka() -> ObrazovkaProblemu {
        ObrazovkaProblemu::nova(StupnicaTv::REFERENCNA, Jazyk::Sk)
    }

    fn kl(o: &mut ObrazovkaProblemu, k: Kluc) -> OdozvaProblemu {
        o.udalost(UdalostProblemu::Kluc(k, Instant::now()))
    }

    #[test]
    fn h477_kategoria_text_nahlad_odoslat() {
        let mut o = obrazovka();
        assert_eq!(o.krok(), Krok::Kategoria);
        kl(&mut o, Kluc::Vpravo);
        kl(&mut o, Kluc::Dole);
        assert_eq!(o.kategoria(), "ovladanie");
        kl(&mut o, Kluc::Ok);
        assert_eq!(o.krok(), Krok::Text);
        // USB klávesnica, ◀ zmaže, číslice ako na telefóne (2 = a, 22 = b)
        for c in "Zvuk".chars() {
            kl(&mut o, Kluc::Znak(c));
        }
        kl(&mut o, Kluc::Vlavo);
        assert_eq!(o.text(), "Zvu");
        let t0 = Instant::now();
        o.udalost(UdalostProblemu::Kluc(Kluc::Cislica(2), t0));
        o.udalost(UdalostProblemu::Kluc(Kluc::Cislica(2), t0));
        assert_eq!(o.text(), "Zvub");
        kl(&mut o, Kluc::Ok);
        kl(&mut o, Kluc::Ok);
        assert_eq!(o.krok(), Krok::Nahlad);
        let odozva = kl(&mut o, Kluc::Ok);
        assert_eq!(
            odozva.prikaz,
            Some(PrikazProblemu::Odoslat { kategoria: "ovladanie", text: "Zvub".into(), s_fotkou: false })
        );
        o.udalost(UdalostProblemu::Ulozene(true));
        assert_eq!(o.krok(), Krok::Hotovo(true));
        assert_eq!(kl(&mut o, Kluc::Ok).prikaz, Some(PrikazProblemu::Zavriet));
    }

    #[test]
    fn h477_mobil_qr_text_a_fotka() {
        let mut o = obrazovka();
        kl(&mut o, Kluc::Ok);
        o.udalost(UdalostProblemu::Kod {
            adresa: "http://192.168.1.5".into(),
            kod: "123 456".into(),
            minut: 10,
        });
        assert!(o.qr().is_some_and(|q| q.verzia <= 4));
        o.udalost(UdalostProblemu::ZMobilu {
            kategoria: Some("iptv".into()),
            text: "Stanica sa seká\u{7}".into(),
        });
        assert_eq!((o.krok(), o.kategoria(), o.text()), (Krok::Nahlad, "iptv", "Stanica sa seká"));
        o.udalost(UdalostProblemu::Fotka { body: vec![0x112233; 6], w: 3, h: 2, kb: 40 });
        assert!(o.ma_fotku());
        // Bez fotky (3. tlačidlo)
        kl(&mut o, Kluc::Vpravo);
        kl(&mut o, Kluc::Vpravo);
        kl(&mut o, Kluc::Ok);
        assert!(!o.ma_fotku());
        o.udalost(UdalostProblemu::Mobil(StavMobilu::Vyprsal));
        assert!(o.qr().is_none());
        assert_eq!(kl(&mut o, Kluc::Domov).prikaz, Some(PrikazProblemu::Zavriet));
    }

    /// Kreslenie všetkých krokov vo všetkých jazykoch a veľkostiach písma (bez paniky).
    #[test]
    fn h477_kreslenie_vsetkych_krokov() {
        use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};
        for j in [Jazyk::Cs, Jazyk::Sk, Jazyk::En] {
            let v = Vzhlad { tema: &orchidea_vzhlad::tema::NOC, pozadie: PozadieDomova::Farebne, jazyk: j };
            let mut stupnice = vec![StupnicaTv::REFERENCNA];
            stupnice.extend(
                VelkostPisma::VSETKY
                    .iter()
                    .map(|&vp| StupnicaTv::pre(&MeraniaObrazovky::z_edid(111, 62, vp))),
            );
            for st in stupnice {
                let mut o = ObrazovkaProblemu::nova(st, j);
                let _ = o.kresli(&v, 1.0);
                kl(&mut o, Kluc::Ok);
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostProblemu::Kod {
                    adresa: "http://192.168.100.200:8080".into(),
                    kod: "123 456".into(),
                    minut: 9,
                });
                o.udalost(UdalostProblemu::Mobil(StavMobilu::ZlyKod(3)));
                for c in "Dlhý popis problému ".repeat(30).chars() {
                    kl(&mut o, Kluc::Znak(c));
                }
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostProblemu::Mobil(StavMobilu::BezSiete));
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostProblemu::Fotka { body: vec![0x808080; 40 * 30], w: 40, h: 30, kb: 120 });
                o.udalost(UdalostProblemu::FotkaZla);
                kl(&mut o, Kluc::Dole);
                kl(&mut o, Kluc::Ok);
                assert_eq!(o.krok(), Krok::Nahlad);
                let _ = o.kresli(&v, 1.0);
                o.udalost(UdalostProblemu::Ulozene(false));
                let _ = o.kresli(&v, 1.0);
            }
        }
    }
}
