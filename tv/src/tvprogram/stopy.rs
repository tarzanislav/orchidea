//! **Návrh k stiahnutiu – výber stôp** (H473, A – aplikácia ORCHIDEA pre Windows; krabička ho zatiaľ neotvára).
//! Vlastník (27. 12.): „tam by som si výber ešte raz skontroloval, označené by boli všetky existujúce stopy
//! a všetky existujúce titulky, ja by som už len, ak by som nejakú stopu nechcel, odznačil a dal všetko
//! k sťahovaniu.“
//!
//! Po otvorení položky hostiteľ spustí krátku **sondu stôp** (`lyra_stiahnutie::sonda_stop` – začiatok súboru
//! alebo prúdu cez Range) a obrazovka ukáže **všetky stopy – obraz, zvuky, titulky – všetky zaškrtnuté**; mená
//! stôp sú podľa pravidiel H471 („Slovenčina – AC-3 5.1“). OK alebo medzera stopu odznačí / zaškrtne (stopa, ktorá
//! sa nedá zapísať – teletext, nepodporený kodek – je sivá s dôvodom), dole tlačidlá **Stiahnuť**, **Stiahnuť
//! všetko** (celý návrh) a **Odobrať**. Výber uloží hostiteľ do položky návrhu a pri sťahovaní ide do
//! `VolbyPrebalenia::vyber` (odznačené = `VyberStop::Okrem`). **Chladné:** bez časovača.

use crate::kreslenie::Vzhlad;
use crate::udalosti::{Kluc, Mys};
use orchidea_pismo::{DOLE, HORE, zmiesaj};
use orchidea_tvprogram::Plocha;
use orchidea_vzhlad::kreslic::{Kreslic, zakladna_v_strede};
use orchidea_vzhlad::miery::StupnicaTv;
use orchidea_vzhlad::prvky_tv::{self, PozadieDomova, rozstup_riadkov};

const H: f32 = 1080.0;

/// Druh stopy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DruhStopyNavrhu {
    Obraz,
    Zvuk,
    Titulky,
    Ine,
}

impl DruhStopyNavrhu {
    pub fn nazov(self) -> &'static str {
        match self {
            DruhStopyNavrhu::Obraz => "Obraz",
            DruhStopyNavrhu::Zvuk => "Zvuk",
            DruhStopyNavrhu::Titulky => "Titulky",
            DruhStopyNavrhu::Ine => "Iné",
        }
    }
}

/// Stopa v zozname.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiadokStopy {
    /// kľúč výberu (PID, TrackNumber, track_ID)
    pub id: u64,
    pub druh: DruhStopyNavrhu,
    /// meno podľa pravidiel („Slovenčina – AC-3 5.1“)
    pub meno: String,
    /// podrobnosti (kodek, rozmer, príznaky)
    pub podrobnosti: String,
    pub zapisatelna: bool,
    pub dovod: Option<String>,
    pub oznacena: bool,
}

/// Stav sondy stôp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StavSondy {
    /// sonda beží (krátka požiadavka)
    Caka,
    Hotovo,
    /// sonda sa nepodarila – stiahnu sa všetky stopy (text bez adresy)
    Chyba(String),
    /// sonda teraz nejde (napr. práve sa sťahuje – jedno spojenie na účet)
    Odlozena(String),
}

/// Údaje obrazovky od hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UdajeStop {
    pub nazov: String,
    /// riadok pod názvom (priečinok, kapitoly)
    pub riadok: String,
    pub stav: StavSondy,
    pub stopy: Vec<RiadokStopy>,
}

/// Príkaz pre hostiteľa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrikazStop {
    /// stopa odznačená (`false`) alebo zaškrtnutá
    Prepni(u64, bool),
    Stiahnut,
    StiahnutVsetko,
    Odobrat,
    Zavriet,
}

/// Odozva.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OdozvaStop {
    pub prikaz: Option<PrikazStop>,
    pub prekresli: bool,
}

/// Tlačidlá dole.
pub const TLACIDLA_STOP: [&str; 3] = ["Stiahnuť", "Stiahnuť všetko", "Odobrať"];

/// Obrazovka výberu stôp.
#[derive(Debug, Clone)]
pub struct ObrazovkaStop {
    st: StupnicaTv,
    u: UdajeStop,
    /// zameranie: 0..n stopy, n..n+3 tlačidlá
    i: usize,
    prvy: usize,
}

impl ObrazovkaStop {
    pub fn nova(st: StupnicaTv, u: UdajeStop) -> ObrazovkaStop {
        let mut o = ObrazovkaStop { st, u, i: 0, prvy: 0 };
        // bez stôp (sonda ešte beží) zameranie na Stiahnuť
        if o.u.stopy.is_empty() {
            o.i = 0;
        }
        o
    }

    pub fn udaje(&self) -> &UdajeStop {
        &self.u
    }

    /// Nové údaje (výsledok sondy) – zameranie na prvú stopu.
    pub fn vymen_udaje(&mut self, u: UdajeStop) {
        let mal = self.u.stopy.len();
        self.u = u;
        if mal == 0 || self.i >= self.u.stopy.len() + TLACIDLA_STOP.len() {
            self.i = 0;
            self.prvy = 0;
        }
    }

    /// Zameranie: `Ok(stopa)` alebo `Err(tlačidlo)`.
    pub fn zameranie(&self) -> Result<usize, usize> {
        let n = self.u.stopy.len();
        if self.i < n { Ok(self.i) } else { Err(self.i - n) }
    }

    fn n(&self) -> usize {
        self.u.stopy.len()
    }

    fn w(&self) -> f32 {
        self.st.sirka_plochy
    }

    fn r(&self, b: f32) -> f32 {
        self.st.rozmer(b)
    }

    fn zoznam_y(&self) -> f32 {
        let st = &self.st;
        st.okraj_y() + rozstup_riadkov(st.nadpis) + rozstup_riadkov(st.popis) + self.r(48.0)
    }

    fn vyska_riadka(&self) -> f32 {
        rozstup_riadkov(self.st.text) + rozstup_riadkov(self.st.popis) + self.r(28.0)
    }

    fn tlacidla_y(&self) -> f32 {
        H - self.st.okraj_y() - self.r(84.0)
    }

    fn na_obrazovke(&self) -> usize {
        (((self.tlacidla_y() - self.r(24.0) - self.zoznam_y()) / self.vyska_riadka()).floor() as usize).max(1)
    }

    fn drz(&mut self) {
        let k = self.na_obrazovke();
        if self.i < self.n() {
            if self.i < self.prvy {
                self.prvy = self.i;
            } else if self.i >= self.prvy + k {
                self.prvy = self.i + 1 - k;
            }
        }
    }

    /// Plocha riadku stopy `i` (body), ak je vidno.
    pub fn plocha_stopy(&self, i: usize) -> Option<Plocha> {
        let k = self.na_obrazovke();
        if i < self.prvy || i >= self.prvy + k || i >= self.n() {
            return None;
        }
        let x = self.st.okraj_x();
        let y = self.zoznam_y() + (i - self.prvy) as f32 * self.vyska_riadka();
        Some(Plocha::nova(x, y, self.w() - 2.0 * x, self.vyska_riadka() - self.r(12.0)))
    }

    /// Plochy tlačidiel (body).
    pub fn plochy_tlacidiel(&self) -> Vec<Plocha> {
        let mut x = self.st.okraj_x();
        let y = self.tlacidla_y();
        TLACIDLA_STOP
            .iter()
            .map(|t| {
                let w = self.r(56.0) + t.chars().count() as f32 * self.st.text.velkost * 0.62;
                let p = Plocha::nova(x, y, w, self.r(68.0));
                x += w + self.r(20.0);
                p
            })
            .collect()
    }

    fn akcia(&mut self) -> OdozvaStop {
        let n = self.n();
        let prikaz = match self.i.checked_sub(n) {
            None => {
                let s = &mut self.u.stopy[self.i];
                if !s.zapisatelna {
                    return OdozvaStop::default();
                }
                s.oznacena = !s.oznacena;
                PrikazStop::Prepni(s.id, s.oznacena)
            }
            Some(0) => PrikazStop::Stiahnut,
            Some(1) => PrikazStop::StiahnutVsetko,
            _ => PrikazStop::Odobrat,
        };
        OdozvaStop { prikaz: Some(prikaz), prekresli: true }
    }

    /// Kláves.
    pub fn kluc(&mut self, k: Kluc) -> OdozvaStop {
        let n = self.n();
        let spolu = n + TLACIDLA_STOP.len();
        let predtym = self.i;
        match k {
            Kluc::Spat => return OdozvaStop { prikaz: Some(PrikazStop::Zavriet), prekresli: false },
            Kluc::Ok | Kluc::Znak(' ') => return self.akcia(),
            Kluc::Hore if self.i >= n && n > 0 => self.i = self.prvy.max(n.saturating_sub(1)).min(n - 1),
            Kluc::Hore if self.i > 0 => self.i -= 1,
            Kluc::Dole if self.i + 1 < n => self.i += 1,
            Kluc::Dole if self.i < n => self.i = n,
            Kluc::Vlavo if self.i > n => self.i -= 1,
            Kluc::Vpravo if self.i >= n && self.i + 1 < spolu => self.i += 1,
            Kluc::Zaciatok => self.i = 0,
            Kluc::Koniec => self.i = n,
            Kluc::StranaDole if self.i < n => self.i = (self.i + self.na_obrazovke()).min(n - 1),
            Kluc::StranaHore if self.i < n => self.i = self.i.saturating_sub(self.na_obrazovke()),
            _ => return OdozvaStop::default(),
        }
        self.drz();
        OdozvaStop { prikaz: None, prekresli: self.i != predtym }
    }

    /// Myš: pohyb zameria, klik na stopu ju odznačí / zaškrtne, klik na tlačidlo ho vykoná; koliesko posúva.
    pub fn mys(&mut self, m: Mys) -> OdozvaStop {
        match m {
            Mys::Koliesko { riadky } => {
                let k = if riadky > 0 { Kluc::Dole } else { Kluc::Hore };
                let mut o = OdozvaStop::default();
                for _ in 0..riadky.unsigned_abs().min(10) {
                    o.prekresli |= self.kluc(k).prekresli;
                }
                o
            }
            Mys::Pohyb { x, y } | Mys::Stlacenie { x, y } => {
                let ciel = (0..self.n())
                    .find(|&i| self.plocha_stopy(i).is_some_and(|p| p.obsahuje(x, y)))
                    .or_else(|| {
                        self.plochy_tlacidiel().iter().position(|p| p.obsahuje(x, y)).map(|i| self.n() + i)
                    });
                let Some(i) = ciel else { return OdozvaStop::default() };
                let zmena = i != self.i;
                self.i = i;
                if matches!(m, Mys::Stlacenie { .. }) {
                    return self.akcia();
                }
                OdozvaStop { prikaz: None, prekresli: zmena }
            }
            Mys::Pustenie { .. } => OdozvaStop::default(),
        }
    }

    /// Kreslenie (téma ORCHIDEE ako ostatné obrazovky sťahovania).
    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        let (t, st) = (v.tema, &self.st);
        let r = |b: f32| st.rozmer(b);
        let w = self.w();
        let mut k = Kreslic::novy(w, H, mierka, t.okolie);
        prvky_tv::pozadie_domova(&mut k, t, PozadieDomova::Farebne, None, st.okraje);
        let x = st.okraj_x();
        let sirka = w - 2.0 * x;
        let mut y = st.okraj_y() + HORE * st.nadpis.velkost;
        let skrat = |k: &Kreslic, s: &str, w: f32, rez| crate::s3::detail::skrat(k, s, w, rez);
        let nadpis = format!("Stopy na stiahnutie – {}", self.u.nazov);
        k.text(&skrat(&k, &nadpis, sirka, st.nadpis), x, y, st.nadpis, t.text);
        y += -DOLE * st.nadpis.velkost + r(12.0) + HORE * st.popis.velkost;
        let pod = match &self.u.stav {
            StavSondy::Caka => "Zisťujem stopy (krátka požiadavka na začiatok súboru) …".to_string(),
            StavSondy::Hotovo => {
                let ozn = self.u.stopy.iter().filter(|s| s.oznacena).count();
                format!(
                    "Označené {ozn} z {} · OK alebo medzera odznačí / zaškrtne · {}",
                    self.u.stopy.len(),
                    self.u.riadok
                )
            }
            StavSondy::Chyba(e) => format!("Stopy sa nepodarilo zistiť ({e}) – stiahnu sa všetky."),
            StavSondy::Odlozena(e) => e.clone(),
        };
        k.text(&skrat(&k, &pod, sirka, st.popis), x, y, st.popis, t.text_druhy);
        let rh = self.vyska_riadka();
        for i in 0..self.n() {
            let Some(p) = self.plocha_stopy(i) else { continue };
            let s = &self.u.stopy[i];
            let zam = self.i == i;
            if zam {
                k.obdlznik(p.x, p.y, p.w, p.h, r(16.0), zmiesaj(t.plocha_vyssia, t.akcent, 50));
            } else {
                k.obdlznik(p.x, p.y, p.w, p.h, r(16.0), t.plocha);
            }
            // zaškrtávacie pole
            let b = r(40.0);
            let (bx, by) = (p.x + r(20.0), p.y + (p.h - b) / 2.0);
            let farba = if s.zapisatelna { t.text } else { t.text_druhy };
            if s.oznacena && s.zapisatelna {
                k.obdlznik(bx, by, b, b, r(8.0), t.akcent);
                k.text_v_strede("✓", bx, b, zakladna_v_strede(by, b, st.text), st.text, t.okolie);
            } else {
                k.ram(bx, by, b, b, r(8.0), r(3.0), farba);
            }
            let tx = bx + b + r(24.0);
            let tw = p.x + p.w - tx - r(20.0);
            let druh = s.druh.nazov();
            let dw = k.sirka(druh, st.text) + r(24.0);
            let y1 = p.y + r(12.0) + HORE * st.text.velkost;
            k.text(druh, tx, y1, st.text, t.text_druhy);
            k.text(&skrat(&k, &s.meno, tw - dw, st.text), tx + dw, y1, st.text, farba);
            let pod = match (&s.dovod, s.zapisatelna) {
                (Some(d), false) => format!("nedá sa zapísať: {d}"),
                _ => s.podrobnosti.clone(),
            };
            let y2 = y1 - DOLE * st.text.velkost + r(6.0) + HORE * st.popis.velkost;
            k.text(&skrat(&k, &pod, tw, st.popis), tx, y2, st.popis, t.text_druhy);
            if zam {
                prvky_tv::zameranie(&mut k, t, p.x, p.y, p.w, p.h, r(16.0));
            }
            let _ = rh;
        }
        if self.n() > self.na_obrazovke() {
            let y0 = self.zoznam_y();
            let h = self.na_obrazovke() as f32 * rh;
            let pw = r(prvky_tv::SIRKA_POSUVNIKA);
            prvky_tv::posuvnik(
                &mut k,
                t,
                w - x + r(8.0),
                y0,
                pw,
                h,
                self.prvy as f32,
                self.na_obrazovke() as f32,
                self.n() as f32,
            );
        }
        for (i, (p, nazov)) in self.plochy_tlacidiel().into_iter().zip(TLACIDLA_STOP).enumerate() {
            let zam = self.i == self.n() + i;
            let plocha = if i == 0 { t.akcent } else { t.plocha_vyssia };
            let farba = if i == 0 { t.okolie } else { t.text };
            k.obdlznik(p.x, p.y, p.w, p.h, r(20.0), plocha);
            k.text_v_strede(nazov, p.x, p.w, zakladna_v_strede(p.y, p.h, st.text), st.text, farba);
            if zam {
                prvky_tv::zameranie(&mut k, t, p.x, p.y, p.w, p.h, r(20.0));
            }
        }
        k
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn udaje() -> UdajeStop {
        let s = |id, druh, meno: &str, zap| RiadokStopy {
            id,
            druh,
            meno: meno.into(),
            podrobnosti: String::new(),
            zapisatelna: zap,
            dovod: (!zap).then(|| "teletext".into()),
            oznacena: zap,
        };
        UdajeStop {
            nazov: "Vymyslený film".into(),
            riadok: String::new(),
            stav: StavSondy::Hotovo,
            stopy: vec![
                s(256, DruhStopyNavrhu::Obraz, "H.264", true),
                s(257, DruhStopyNavrhu::Zvuk, "Slovenčina – AAC 2.0", true),
                s(258, DruhStopyNavrhu::Zvuk, "Angličtina – AAC 2.0", true),
                s(260, DruhStopyNavrhu::Ine, "Teletext", false),
            ],
        }
    }

    #[test]
    fn odznacenie_a_tlacidla() {
        let st = StupnicaTv::pre(&MeraniaObrazovky::z_edid(0, 0, VelkostPisma::Bezne));
        let mut o = ObrazovkaStop::nova(st, udaje());
        o.kluc(Kluc::Dole);
        o.kluc(Kluc::Dole);
        assert_eq!(o.kluc(Kluc::Znak(' ')).prikaz, Some(PrikazStop::Prepni(258, false)));
        assert!(!o.udaje().stopy[2].oznacena);
        o.kluc(Kluc::Dole);
        assert_eq!(o.kluc(Kluc::Ok).prikaz, None, "nezapísateľná stopa sa nedá zaškrtnúť");
        o.kluc(Kluc::Dole);
        assert_eq!(o.zameranie(), Err(0));
        o.kluc(Kluc::Vpravo);
        assert_eq!(o.kluc(Kluc::Ok).prikaz, Some(PrikazStop::StiahnutVsetko));
        // myš: klik na prvú stopu ju odznačí
        let p = o.plocha_stopy(0).unwrap();
        let odozva = o.mys(Mys::Stlacenie { x: p.x + 10.0, y: p.y + 10.0 });
        assert_eq!(odozva.prikaz, Some(PrikazStop::Prepni(256, false)));
        assert_eq!(o.kluc(Kluc::Spat).prikaz, Some(PrikazStop::Zavriet));
    }
}
