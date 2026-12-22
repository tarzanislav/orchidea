//! Časť **Živá TV (IPTV)**: pridanie zdroja obrazovkou TV [`PridanieZdroja`] – **predvolene Xtream Codes** (server,
//! meno, heslo; vlastník 22. 12.), aj zoznam M3U – overenie pracovníkom (načíta stanice) a uloženie do trezora.
//! Uložený zdroj: panel s menovkou a počtom staníc. **Ďalší krok:** mriežka staníc `orchidea_tv::iptv::ZivaTv`
//! (s vlastným ľavým menu IPTV ako na TV), program EPG, VOD a prehrávanie.

use crate::obrazovky::{InfoPanel, OdozvaObsahu, kluc_panela};
use crate::praca::{TajnyText, Uloha, Vysledok};
use crate::texty::{text, text_s};
use orchidea_lokalizacia::Jazyk;
use orchidea_tv::iptv::{PridanieZdroja, PrikazZdroja, StavZdroja, UdalostZdroja};
use orchidea_tv::udalosti::{Kluc, Mys};
use orchidea_vzhlad::miery::StupnicaTv;

/// Stav časti IPTV.
#[derive(Debug)]
pub enum StavIptv {
    /// zdroj nie je – panel „Pridať zdroj“
    BezZdroja,
    /// pridanie zdroja (celá obrazovka)
    Pridanie(Box<PridanieZdroja>),
    /// uložený zdroj; `stanic` – počet po načítaní (`None` = načítava sa), `chyba` – načítanie zlyhalo
    Zdroj { menovka: String, stanic: Option<usize>, chyba: bool },
}

/// Odozva časti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OdozvaIptv {
    Nic,
    Prekresli,
    DoMenu,
    /// zdroj overený – jadro ho uloží do trezora (zápis `lyra_iptv::ZoznamZdrojov`) a zameria menu
    Uloz(TajnyText),
}

/// Časť IPTV.
#[derive(Debug)]
pub struct CastIptv {
    pub stav: StavIptv,
    st: StupnicaTv,
    lavy: f32,
    pub riadkov_panela: usize,
}

impl CastIptv {
    /// `menovka` uloženého zdroja (z trezora) – stanice sa načítajú pri prvom otvorení časti.
    pub fn nova(st: StupnicaTv, menovka: Option<String>) -> CastIptv {
        let stav = match menovka {
            Some(menovka) => StavIptv::Zdroj { menovka, stanic: None, chyba: false },
            None => StavIptv::BezZdroja,
        };
        CastIptv { stav, st, lavy: 0.0, riadkov_panela: 1 }
    }

    pub fn nastav_plochu(&mut self, lavy: f32) {
        self.lavy = lavy;
    }

    pub fn na_celu_obrazovku(&self) -> bool {
        matches!(self.stav, StavIptv::Pridanie(_))
    }

    /// Píše sa do poľa (adresa, meno, heslo).
    pub fn pise(&self) -> bool {
        matches!(&self.stav, StavIptv::Pridanie(p) if matches!(p.stav(), StavZdroja::Pole(_)))
    }

    /// Menovka uloženého zdroja.
    pub fn menovka(&self) -> Option<&str> {
        match &self.stav {
            StavIptv::Zdroj { menovka, .. } => Some(menovka),
            _ => None,
        }
    }

    /// Časť sa ukázala (menu): stanice uloženého zdroja ešte neboli načítané → úloha.
    pub fn pri_otvoreni(&mut self, ulohy: &mut Vec<Uloha>) {
        if let StavIptv::Zdroj { stanic: None, chyba: false, .. } = &self.stav
            && !ulohy.iter().any(|u| matches!(u, Uloha::IptvStanice))
        {
            ulohy.push(Uloha::IptvStanice);
        }
    }

    pub fn panel(&self, j: Jazyk) -> Option<InfoPanel> {
        Some(match &self.stav {
            StavIptv::BezZdroja => InfoPanel::z_klucov(
                j,
                "iptv.bez_zdroja.nadpis",
                "iptv.bez_zdroja.text",
                Some("iptv.bez_zdroja.tlacidlo"),
            ),
            StavIptv::Zdroj { menovka, stanic, chyba } => {
                let prvy = match (stanic, chyba) {
                    (_, true) => text(j, "iptv.zdroj.chyba").to_string(),
                    (Some(n), _) => text_s(j, "iptv.zdroj.stanic", &[("pocet", &n.to_string())]),
                    (None, _) => text(j, "iptv.zdroj.nacitavam").to_string(),
                };
                InfoPanel {
                    nadpis: text_s(j, "iptv.zdroj.nadpis", &[("menovka", menovka)]),
                    riadky: vec![prvy, text(j, "iptv.zdroj.dalsi_krok").to_string()],
                    tlacidlo: (stanic.is_some() || *chyba)
                        .then(|| text(j, "iptv.zdroj.tlacidlo").to_string()),
                }
            }
            StavIptv::Pridanie(_) => return None,
        })
    }

    /// Pridanie zdroja so zameraným **Xtream Codes** (obrazovka TV začína na M3U – posun o jednu voľbu).
    fn otvor_pridanie(&mut self) {
        let mut p = PridanieZdroja::nova(self.st);
        p.udalost(UdalostZdroja::Kluc(Kluc::Dole));
        self.stav = StavIptv::Pridanie(Box::new(p));
    }

    pub fn tlacidlo(&mut self, ulohy: &mut Vec<Uloha>) -> OdozvaIptv {
        match &mut self.stav {
            StavIptv::BezZdroja => self.otvor_pridanie(),
            StavIptv::Zdroj { stanic, chyba, .. } => {
                *stanic = None;
                *chyba = false;
                ulohy.push(Uloha::IptvStanice);
            }
            StavIptv::Pridanie(_) => return OdozvaIptv::Nic,
        }
        OdozvaIptv::Prekresli
    }

    pub fn kluc(&mut self, j: Jazyk, k: Kluc, ulohy: &mut Vec<Uloha>) -> OdozvaIptv {
        if let StavIptv::Pridanie(p) = &mut self.stav {
            let o = p.udalost(UdalostZdroja::Kluc(k));
            return match o.prikaz {
                Some(PrikazZdroja::Uloz(z)) => {
                    ulohy.push(Uloha::IptvOver { zdroj: z });
                    OdozvaIptv::Prekresli
                }
                Some(PrikazZdroja::Zavriet) | Some(PrikazZdroja::ZrusOverenie) => {
                    // Späť: výsledok overenia sa zahodí (stav už nie je Pridanie)
                    self.stav = StavIptv::BezZdroja;
                    OdozvaIptv::DoMenu
                }
                None if o.prekresli.is_some() => OdozvaIptv::Prekresli,
                None => OdozvaIptv::Nic,
            };
        }
        let Some(p) = self.panel(j) else { return OdozvaIptv::Nic };
        match kluc_panela(&p, k) {
            OdozvaObsahu::Akcia(_) => self.tlacidlo(ulohy),
            OdozvaObsahu::DoMenu => OdozvaIptv::DoMenu,
            _ => OdozvaIptv::Nic,
        }
    }

    pub fn mys(&mut self, m: Mys, ulohy: &mut Vec<Uloha>) -> OdozvaIptv {
        if self.na_celu_obrazovku() {
            return OdozvaIptv::Nic;
        }
        let t = InfoPanel::tlacidlo(&self.st, self.lavy, self.riadkov_panela);
        match m {
            Mys::Stlacenie { x, y } if x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h => {
                self.tlacidlo(ulohy)
            }
            _ => OdozvaIptv::Nic,
        }
    }

    pub fn vysledok(&mut self, v: Vysledok) -> OdozvaIptv {
        match v {
            Vysledok::IptvOverene { menovka, stanic, zapis } => {
                if !self.na_celu_obrazovku() {
                    return OdozvaIptv::Nic;
                }
                self.stav = StavIptv::Zdroj { menovka, stanic: Some(stanic), chyba: false };
                OdozvaIptv::Uloz(zapis)
            }
            Vysledok::IptvChyba(ch) => {
                let StavIptv::Pridanie(p) = &mut self.stav else { return OdozvaIptv::Nic };
                p.udalost(UdalostZdroja::Chyba(ch));
                OdozvaIptv::Prekresli
            }
            Vysledok::IptvStanice { menovka, stanic } => {
                if !matches!(self.stav, StavIptv::Zdroj { .. }) {
                    return OdozvaIptv::Nic;
                }
                self.stav = StavIptv::Zdroj { menovka, stanic: Some(stanic), chyba: false };
                OdozvaIptv::Prekresli
            }
            Vysledok::IptvChybaStanic => {
                let StavIptv::Zdroj { chyba, .. } = &mut self.stav else { return OdozvaIptv::Nic };
                *chyba = true;
                OdozvaIptv::Prekresli
            }
            _ => OdozvaIptv::Nic,
        }
    }

    /// Zabudnúť zdroj (nastavenia) – súbor zmaže jadro aplikácie.
    pub fn zabudni(&mut self) {
        self.stav = StavIptv::BezZdroja;
    }

    /// Obrazovka pridania zdroja (kreslenie).
    pub fn pridanie(&self) -> Option<&PridanieZdroja> {
        match &self.stav {
            StavIptv::Pridanie(p) => Some(p),
            _ => None,
        }
    }
}
