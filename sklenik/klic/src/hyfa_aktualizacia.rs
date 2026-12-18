//! **H317 – servis aktualizácií Hýfou** (nadväzuje na R264 – systém v pamäti po sieti so skúškou a potvrdením
//! zberačom, a H262 – jadro Amlogic A/B; oba ostávajú, Hýfa pridáva tri poistky):
//!
//! 1. **Chladný čas:** reštart do pripravenej verzie Hýfa odloží ([`crate::aktualizacia::hyfa_odklad`]), kým nie je
//!    krabička chladná (teplota aspoň [`CHLADNE_POD_CIELOM_C`] pod cieľom profilu, bez núdze), mimo okna prednosti
//!    domácnosti a bez filmu. Teplo má prednosť vždy; ostatné dôvody odložia reštart najviac o [`NAJDLHSI_ODKLAD_S`].
//! 2. **Zdravie pred:** pred reštartom riadok `HYFA aktualizacia udalost=pred_restartom …` (teplota, chyby V/V,
//!    pády Hýfy) – zberač ho porovná so stavom po aktualizácii.
//! 3. **Zdravie po:** skúšaná verzia (R264 – na skúške, ešte nepotvrdená) sa potvrdí až po posudku Hýfy
//!    ([`crate::aktualizacia::hyfa_posudok`]): po [`POSUDOK_PO_S`] behu musí byť známa teplota, bez núdze tepla,
//!    Domov bežať (ak má), Hýfa najviac 1 pád a žiadne nové chyby V/V karty. **Nezdravá** verzia sa hneď označí
//!    ako zlyhaná a krabička sa vráti k **predošlej potvrdenej verzii** (inak KLÍČ z karty). Kým Hýfa neposúdi do
//!    [`POSUDOK_NAJNESKOR_S`], rozhodne ako doteraz zberač (poistka v `aktualizacia.rs` – nič sa nezasekne).
//!
//! Hýfa vypnutá (`hyfa=` chýba alebo `nie`) = správanie R264 bez zmeny.

/// Chladný čas: teplota aspoň toľko pod cieľom profilu (°C).
pub const CHLADNE_POD_CIELOM_C: f64 = 5.0;
/// Najdlhší odklad reštartu pre okno domácnosti alebo film (s) – teplo odkladá bez stropu.
pub const NAJDLHSI_ODKLAD_S: f64 = 6.0 * 3600.0;
/// Posudok zdravia najskôr po toľkých sekundách behu skúšanej verzie.
pub const POSUDOK_PO_S: f64 = 300.0;
/// Posudok najneskôr (R264 čaká na potvrdenie 15 min).
pub const POSUDOK_NAJNESKOR_S: f64 = 600.0;

/// Vstup jedného kroku.
#[derive(Debug, Clone, Default)]
pub struct VstupServisu {
    pub dt_s: f64,
    /// Hýfa zapnutá (`hyfa=ano`)
    pub zapnuta: bool,
    /// skúšaná verzia R264 ešte nepotvrdená
    pub na_skuske: bool,
    /// nová verzia čaká na reštart
    pub pripravena: bool,
    pub teplota: Option<f64>,
    pub ciel: f64,
    pub nudza: bool,
    pub film: bool,
    /// v okne prednosti domácnosti (17–23 h)
    pub v_okne_domacnosti: bool,
    /// krabička má Domov (TV) – po aktualizácii musí bežať
    pub domov_ocakavany: bool,
    pub domov_bezi: bool,
    /// pády Hýfy od štartu
    pub pady_hyfy: u32,
    /// chyby V/V karty od štartu
    pub chyby_io: u32,
}

/// Výstup pre KLÍČ.
#[derive(Debug, Clone, PartialEq)]
pub enum Vystup {
    /// odložiť (`true`) alebo pustiť (`false`) reštart do novej verzie
    Odklad(bool),
    /// posudok skúšanej verzie (`crate::aktualizacia::HYFA_*`) a dôvod
    Posudok(u8, String),
    Riadok(String),
}

/// Stav servisu medzi krokmi.
#[derive(Debug, Clone, Default)]
pub struct ServisAktualizacii {
    beh_s: f64,
    posudok: Option<u8>,
    bez_teploty_s: f64,
    nudza_bola: bool,
    domov_bezal: bool,
    odklad: Option<bool>,
    odklad_s: f64,
}

/// Posudky (rovnaké čísla ako v `crate::aktualizacia`).
pub const NEPOSUDZUJE: u8 = 0;
pub const POSUDZUJE: u8 = 1;
pub const ZDRAVA: u8 = 2;
pub const NEZDRAVA: u8 = 3;

fn c1(x: Option<f64>) -> String {
    x.map_or("-".into(), |x| format!("{x:.1}"))
}

impl ServisAktualizacii {
    pub fn novy() -> ServisAktualizacii {
        ServisAktualizacii::default()
    }

    /// Prečo nie je chladný čas (`None` = je).
    pub fn prekazka(v: &VstupServisu) -> Option<&'static str> {
        if v.nudza {
            Some("nudza_tepla")
        } else if v.teplota.is_none_or(|t| t > v.ciel - CHLADNE_POD_CIELOM_C) {
            Some("teplo")
        } else if v.film {
            Some("film")
        } else if v.v_okne_domacnosti {
            Some("okno_domacnosti")
        } else {
            None
        }
    }

    pub fn krok(&mut self, v: &VstupServisu) -> Vec<Vystup> {
        let mut out = Vec::new();
        let dt = v.dt_s.clamp(0.0, 60.0);
        self.beh_s += dt;
        if !v.zapnuta {
            if self.odklad != Some(false) {
                self.odklad = Some(false);
                out.push(Vystup::Odklad(false));
            }
            if self.posudok.is_some_and(|p| p != NEPOSUDZUJE) {
                self.posudok = Some(NEPOSUDZUJE);
                out.push(Vystup::Posudok(NEPOSUDZUJE, "hyfa_vypnuta".into()));
            }
            return out;
        }
        self.posudok_po(v, dt, &mut out);
        self.chladny_cas(v, dt, &mut out);
        out
    }

    fn posudok_po(&mut self, v: &VstupServisu, dt: f64, out: &mut Vec<Vystup>) {
        if !v.na_skuske {
            return;
        }
        if self.posudok.is_none() {
            self.posudok = Some(POSUDZUJE);
            out.push(Vystup::Posudok(POSUDZUJE, "zacina".into()));
            out.push(Vystup::Riadok(
                "HYFA aktualizacia udalost=posudok_zacal verzia_na_skuske=ano (H317)".into(),
            ));
        }
        if self.posudok != Some(POSUDZUJE) {
            return;
        }
        if v.teplota.is_none() {
            self.bez_teploty_s += dt;
        }
        self.nudza_bola |= v.nudza;
        self.domov_bezal |= v.domov_bezi;
        let mut zle = Vec::new();
        if self.bez_teploty_s > 60.0 {
            zle.push("bez_teploty");
        }
        if self.nudza_bola {
            zle.push("nudza_tepla");
        }
        if v.pady_hyfy > 1 {
            zle.push("pady_hyfy");
        }
        if v.chyby_io > 0 {
            zle.push("chyby_io_karty");
        }
        let domov_chyba = v.domov_ocakavany && !self.domov_bezal;
        let rozhodni = (zle.is_empty() && !domov_chyba && self.beh_s >= POSUDOK_PO_S)
            || (!zle.is_empty() && self.beh_s >= 60.0)
            || self.beh_s >= POSUDOK_NAJNESKOR_S;
        if !rozhodni {
            return;
        }
        if domov_chyba {
            zle.push("domov_nebezi");
        }
        let (p, dovod) = if zle.is_empty() { (ZDRAVA, "ok".to_string()) } else { (NEZDRAVA, zle.join(",")) };
        self.posudok = Some(p);
        out.push(Vystup::Riadok(format!(
            "HYFA rozhodnutie co=posudok_verzie preco={dovod} udaje=beh_s:{:.0},t:{},pady_hyfy:{},chyby_io:{},domov:{} \
             vysledok={}",
            self.beh_s,
            c1(v.teplota),
            v.pady_hyfy,
            v.chyby_io,
            if self.domov_bezal { "bezi" } else { "nebezi" },
            if p == ZDRAVA { "zdrava_potvrdi_zberac" } else { "nezdrava_navrat_k_predoslej" }
        )));
        out.push(Vystup::Posudok(p, dovod));
    }

    fn chladny_cas(&mut self, v: &VstupServisu, dt: f64, out: &mut Vec<Vystup>) {
        if !v.pripravena {
            self.odklad_s = 0.0;
            if self.odklad != Some(false) {
                self.odklad = Some(false);
                out.push(Vystup::Odklad(false));
            }
            return;
        }
        let prekazka = Self::prekazka(v);
        // teplo odkladá vždy; okno domácnosti a film najviac NAJDLHSI_ODKLAD_S
        let odlozit = match prekazka {
            Some("nudza_tepla" | "teplo") => true,
            Some(_) => self.odklad_s < NAJDLHSI_ODKLAD_S,
            None => false,
        };
        if odlozit {
            self.odklad_s += dt;
        }
        if self.odklad != Some(odlozit) {
            self.odklad = Some(odlozit);
            out.push(Vystup::Riadok(format!(
                "HYFA rozhodnutie co={} preco={} udaje=t:{},ciel:{:.0},odklad_min:{:.0} vysledok=vykonane",
                if odlozit { "odlozit_restart_aktualizacie" } else { "pustit_restart_aktualizacie" },
                prekazka.unwrap_or("chladny_cas"),
                c1(v.teplota),
                v.ciel,
                self.odklad_s / 60.0
            )));
            if !odlozit {
                out.push(Vystup::Riadok(format!(
                    "HYFA aktualizacia udalost=pred_restartom t={} pady_hyfy={} chyby_io={} (H317)",
                    c1(v.teplota),
                    v.pady_hyfy,
                    v.chyby_io
                )));
            }
            out.push(Vystup::Odklad(odlozit));
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn vstup() -> VstupServisu {
        VstupServisu {
            dt_s: 30.0,
            zapnuta: true,
            teplota: Some(45.0),
            ciel: 55.0,
            domov_ocakavany: true,
            domov_bezi: true,
            ..VstupServisu::default()
        }
    }

    #[test]
    fn chladny_cas_odklada_restart() {
        let mut s = ServisAktualizacii::novy();
        let mut v = vstup();
        v.pripravena = true;
        v.teplota = Some(52.0);
        let o = s.krok(&v);
        assert!(o.contains(&Vystup::Odklad(true)), "{o:?}");
        assert!(o.iter().any(|x| matches!(x, Vystup::Riadok(r) if r.contains("preco=teplo"))), "{o:?}");
        // okno domácnosti: odklad najviac 6 h
        v.teplota = Some(45.0);
        v.v_okne_domacnosti = true;
        assert!(s.krok(&v).is_empty(), "odklad trvá");
        let mut pustene = false;
        for _ in 0..(7 * 120) {
            if s.krok(&v).contains(&Vystup::Odklad(false)) {
                pustene = true;
                break;
            }
        }
        assert!(pustene, "po 6 h okno domácnosti reštart nezdrží");
        // teplo odkladá bez stropu
        v.teplota = Some(54.0);
        assert!(s.krok(&v).contains(&Vystup::Odklad(true)));
        // chladno → pustiť a hlásenie zdravia pred reštartom
        v.teplota = Some(44.0);
        v.v_okne_domacnosti = false;
        let o = s.krok(&v);
        assert!(o.contains(&Vystup::Odklad(false)), "{o:?}");
        assert!(
            o.iter().any(|x| matches!(x, Vystup::Riadok(r) if r.contains("udalost=pred_restartom"))),
            "{o:?}"
        );
    }

    #[test]
    fn posudok_zdravej_a_nezdravej_verzie() {
        let mut s = ServisAktualizacii::novy();
        let mut v = vstup();
        v.na_skuske = true;
        let o = s.krok(&v);
        assert!(o.contains(&Vystup::Posudok(POSUDZUJE, "zacina".into())), "{o:?}");
        let mut posudok = None;
        for _ in 0..20 {
            for x in s.krok(&v) {
                if let Vystup::Posudok(p, _) = x {
                    posudok = Some(p);
                }
            }
        }
        assert_eq!(posudok, Some(ZDRAVA));
        // nová verzia s chybami V/V karty – nezdravá po minúte
        let mut s = ServisAktualizacii::novy();
        v.chyby_io = 3;
        let mut posudok = None;
        for _ in 0..4 {
            for x in s.krok(&v) {
                if let Vystup::Posudok(p, d) = x {
                    posudok = Some((p, d));
                }
            }
        }
        assert_eq!(posudok, Some((NEZDRAVA, "chyby_io_karty".into())));
        // Domov sa nespustil do 10 min – nezdravá
        let mut s = ServisAktualizacii::novy();
        v.chyby_io = 0;
        v.domov_bezi = false;
        let mut posudok = None;
        for _ in 0..25 {
            for x in s.krok(&v) {
                if let Vystup::Posudok(p, d) = x {
                    posudok = Some((p, d));
                }
            }
        }
        assert_eq!(posudok, Some((NEZDRAVA, "domov_nebezi".into())));
        // vypnutá Hýfa – posudok späť na „neposudzuje“ (R264 bez zmeny)
        v.zapnuta = false;
        assert!(s.krok(&v).contains(&Vystup::Posudok(NEPOSUDZUJE, "hyfa_vypnuta".into())));
    }
}
