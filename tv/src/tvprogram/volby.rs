//! **Nastavenia TV programu** (H473) – jednoduchý zoznam „voľba – hodnota“ (skupina TV program v Nastaveniach
//! aplikácie ORCHIDEA): OK alebo medzera prepne hodnotu na ďalšiu (hostiteľ zmení `NastaveniaTvProgramu` a pošle
//! nové riadky), Späť zavrie. Voľby a ich názvy sú v `orchidea_tvprogram::nastavenia::VOLBY_TV` podľa
//! `nastavenia.json` Večernice. Chladné – bez časovača.

use crate::kreslenie::Vzhlad;
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_tvprogram::Plocha;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova};

const H: f32 = 1080.0;

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrikazVolieb {
    /// prepnúť voľbu (index riadka)
    Zmen(usize),
    Zavriet,
}

/// Obrazovka zoznamu volieb.
#[derive(Debug, Clone)]
pub struct ObrazovkaVolieb {
    st: StupnicaTv,
    nadpis: String,
    riadky: Vec<(String, String)>,
    i: usize,
    prvy: usize,
}

impl ObrazovkaVolieb {
    pub fn nova(st: StupnicaTv, nadpis: &str, riadky: Vec<(String, String)>) -> ObrazovkaVolieb {
        ObrazovkaVolieb { st, nadpis: nadpis.into(), riadky, i: 0, prvy: 0 }
    }

    pub fn riadky(&self) -> &[(String, String)] {
        &self.riadky
    }

    pub fn zamerany(&self) -> usize {
        self.i
    }

    /// Nové hodnoty (po zmene) – zameranie ostane.
    pub fn vymen_riadky(&mut self, riadky: Vec<(String, String)>) {
        self.riadky = riadky;
        self.i = self.i.min(self.riadky.len().saturating_sub(1));
    }

    fn r(&self, b: f32) -> f32 {
        self.st.rozmer(b)
    }

    fn zoznam_y(&self) -> f32 {
        self.st.okraj_y() + (HORE - DOLE) * self.st.nadpis.velkost + self.r(40.0)
    }

    fn vyska(&self) -> f32 {
        self.st.text.velkost * (HORE - DOLE) + self.r(32.0)
    }

    fn na_obrazovke(&self) -> usize {
        (((H - self.st.okraj_y() - self.zoznam_y()) / self.vyska()).floor() as usize).max(1)
    }

    /// Plocha riadku (body), ak je vidno.
    pub fn plocha(&self, i: usize) -> Option<Plocha> {
        if i < self.prvy || i >= self.prvy + self.na_obrazovke() || i >= self.riadky.len() {
            return None;
        }
        let x = self.st.okraj_x();
        let y = self.zoznam_y() + (i - self.prvy) as f32 * self.vyska();
        Some(Plocha::nova(x, y, self.st.sirka_plochy - 2.0 * x, self.vyska() - self.r(8.0)))
    }

    /// Kláves.
    pub fn kluc(&mut self, k: Kluc) -> (Option<PrikazVolieb>, bool) {
        let n = self.riadky.len();
        let pred = self.i;
        match k {
            Kluc::Spat => return (Some(PrikazVolieb::Zavriet), false),
            Kluc::Ok | Kluc::Znak(' ') if n > 0 => return (Some(PrikazVolieb::Zmen(self.i)), true),
            Kluc::Hore if self.i > 0 => self.i -= 1,
            Kluc::Dole if self.i + 1 < n => self.i += 1,
            _ => return (None, false),
        }
        let k = self.na_obrazovke();
        if self.i < self.prvy {
            self.prvy = self.i;
        } else if self.i >= self.prvy + k {
            self.prvy = self.i + 1 - k;
        }
        (None, pred != self.i)
    }

    /// Myš: pohyb zameria, klik prepne.
    pub fn mys(&mut self, m: Mys) -> (Option<PrikazVolieb>, bool) {
        match m {
            Mys::Pohyb { x, y } | Mys::Stlacenie { x, y } => {
                let Some(i) =
                    (0..self.riadky.len()).find(|&i| self.plocha(i).is_some_and(|p| p.obsahuje(x, y)))
                else {
                    return (None, false);
                };
                let zmena = i != self.i;
                self.i = i;
                if matches!(m, Mys::Stlacenie { .. }) {
                    return (Some(PrikazVolieb::Zmen(i)), true);
                }
                (None, zmena)
            }
            Mys::Koliesko { riadky } => self.kluc(if riadky > 0 { Kluc::Dole } else { Kluc::Hore }),
            Mys::Pustenie { .. } => (None, false),
        }
    }

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st) = (v.tema, &self.st);
        let w = st.sirka_plochy;
        let mut k = Kreslic::novy(w, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let x = st.okraj_x();
        k.text(&self.nadpis, x, st.okraj_y() + HORE * st.nadpis.velkost, st.nadpis, t.text);
        for i in 0..self.riadky.len() {
            let Some(p) = self.plocha(i) else { continue };
            let zam = i == self.i;
            let plocha = if zam { zmiesaj(t.plocha_vyssia, t.akcent, 50) } else { t.plocha };
            k.obdlznik(p.x, p.y, p.w, p.h, self.r(14.0), plocha);
            let (nazov, hodnota) = &self.riadky[i];
            let z = zakladna_v_strede(p.y, p.h, st.text);
            k.text(nazov, p.x + self.r(24.0), z, st.text, t.text);
            k.text_vpravo(hodnota, p.x + p.w - self.r(24.0), z, st.text, t.text_druhy);
            if zam {
                prvky_tv::zameranie(&mut k, t, p.x, p.y, p.w, p.h, self.r(14.0));
            }
        }
        k
    }
}
