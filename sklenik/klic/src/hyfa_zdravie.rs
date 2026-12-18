//! **H317 – denný súhrn zdravia krabičky Hýfou** (`HYFA zdravie …` → zberač `HYFA_ZDRAVIE_*` a `HYFA_DENNIK_*`).
//!
//! Raz za deň (po polnoci miestneho času; bez hodín zo siete po 24 h behu) jeden riadok za uplynulý deň:
//! - **teplota**: najnižšia, priemerná, najvyššia, minúty nad cieľom profilu, tepelná rezerva a stupeň odomknutia;
//! - **pády**: pády a reštarty Hýfy (riadky `HYFA stav_hyfy udalost=pad`), behov KLÍČA od štartu (čas behu);
//! - **sieť**: podiel času so zberačom, počet výpadkov zberača;
//! - **úložisko**: odporúčanie z poslednej diagnostiky (`HYFA ulozisko`) a chyby V/V jadra od štartu;
//! - **verzie**: KLÍČ (commit), jadro Linux.
//!
//! Čistá logika ([`ZdravieDna`]) – hlavná slučka KLÍČA dáva vzorky; nič sa nezapisuje na kartu.

use std::sync::Mutex;

/// Posledný riadok diagnostiky úložiska (vlákno kontroly karty ho zapíše, súhrn zdravia ho prečíta).
static ULOZISKO: Mutex<Option<String>> = Mutex::new(None);

/// Zapamätá posledný riadok `HYFA ulozisko …` pre súhrn zdravia.
pub fn zapamataj_ulozisko(r: &str) {
    *crate::posledna_sanca::zamkni(&ULOZISKO) = Some(r.to_string());
}

fn pole<'a>(t: &'a str, kluc: &str) -> Option<&'a str> {
    t.split_whitespace().find_map(|p| p.strip_prefix(kluc).and_then(|z| z.strip_prefix('=')))
}

/// Vzorka jedného kroku hlavnej slučky.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vzorka {
    pub dt_s: f64,
    pub teplota: Option<f64>,
    pub ciel: f64,
    /// zberač odpovedá
    pub zberac: bool,
    /// miestny čas (s od 1970), ak sú hodiny zo siete
    pub miestne_s: Option<i64>,
    pub rezerva: Option<f64>,
    pub stupen: usize,
}

/// Súhrn jedného dňa.
#[derive(Debug, Clone, Default)]
pub struct ZdravieDna {
    den: Option<i64>,
    behu_s: f64,
    t_min: Option<f64>,
    t_max: Option<f64>,
    t_sum: f64,
    t_n: u64,
    nad_cielom_s: f64,
    zberac_s: f64,
    spolu_s: f64,
    vypadkov: u32,
    zberac_predtym: Option<bool>,
    pady_hyfy: u32,
    restarty_hyfy: u32,
    rezerva_min: Option<f64>,
    stupen_max: usize,
}

fn c1(x: Option<f64>) -> String {
    x.map_or("-".into(), |x| format!("{x:.1}"))
}

/// Dátum RRRR-MM-DD z dní od 1970 (Hinnant, „civil_from_days“).
fn datum(dni: i64) -> String {
    let z = dni + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

impl ZdravieDna {
    pub fn novy() -> ZdravieDna {
        ZdravieDna::default()
    }

    /// Riadky Hýfy (pády, reštarty) – volá sa s riadkami kroku.
    pub fn riadky(&mut self, riadky: &[String]) {
        for r in riadky {
            if r.starts_with("HYFA stav_hyfy udalost=pad") {
                self.pady_hyfy += 1;
            } else if r.starts_with("HYFA stav_hyfy udalost=restart_klicom") {
                self.restarty_hyfy += 1;
            }
        }
    }

    /// Jeden krok; vráti riadok `HYFA zdravie …` za uplynulý deň, keď sa deň skončil.
    pub fn krok(&mut self, v: &Vzorka, verzia: &str, jadro: &str, ulozisko: Option<&str>) -> Option<String> {
        let den = v.miestne_s.map(|s| s.div_euclid(86_400));
        let koniec = match (self.den, den) {
            (Some(a), Some(b)) => b > a,
            // bez hodín: každých 24 h behu
            (None, None) => self.spolu_s >= 86_400.0,
            (None, Some(_)) => {
                self.den = den;
                false
            }
            (Some(_), None) => false,
        };
        let r = if koniec && self.spolu_s > 0.0 {
            let r = self.riadok(verzia, jadro, ulozisko);
            *self = ZdravieDna {
                den,
                behu_s: self.behu_s,
                zberac_predtym: self.zberac_predtym,
                ..ZdravieDna::default()
            };
            Some(r)
        } else {
            None
        };
        self.zapocitaj(v);
        r
    }

    fn zapocitaj(&mut self, v: &Vzorka) {
        let dt = v.dt_s.clamp(0.0, 60.0);
        self.behu_s += dt;
        self.spolu_s += dt;
        if let Some(t) = v.teplota {
            self.t_min = Some(self.t_min.map_or(t, |m| m.min(t)));
            self.t_max = Some(self.t_max.map_or(t, |m| m.max(t)));
            self.t_sum += t;
            self.t_n += 1;
            if t >= v.ciel {
                self.nad_cielom_s += dt;
            }
        }
        if v.zberac {
            self.zberac_s += dt;
        } else if self.zberac_predtym == Some(true) {
            self.vypadkov += 1;
        }
        self.zberac_predtym = Some(v.zberac);
        if let Some(r) = v.rezerva {
            self.rezerva_min = Some(self.rezerva_min.map_or(r, |m| m.min(r)));
        }
        self.stupen_max = self.stupen_max.max(v.stupen);
    }

    /// Riadok za deň (aj pre skúšky).
    pub fn riadok(&self, verzia: &str, jadro: &str, ulozisko: Option<&str>) -> String {
        let den = self.den.map_or("-".into(), datum);
        let t_avg = (self.t_n > 0).then(|| self.t_sum / self.t_n as f64);
        let siet = if self.spolu_s > 0.0 { 100.0 * self.zberac_s / self.spolu_s } else { 0.0 };
        let (odp, chyby) = ulozisko.map_or(("-", "-"), |u| {
            (pole(u, "odporucanie").unwrap_or("-"), pole(u, "chyby_io").unwrap_or("-"))
        });
        format!(
            "HYFA zdravie den={den} t_min={} t_avg={} t_max={} nad_cielom_min={:.0} rezerva_min={} stupen_max={} \
             pady_hyfy={} restarty_hyfy={} behu_h={:.1} zberac_pct={siet:.0} vypadky_zberaca={} ulozisko={odp} \
             chyby_io={chyby} verzia={verzia} jadro={jadro} (H317)",
            c1(self.t_min),
            c1(t_avg),
            c1(self.t_max),
            self.nad_cielom_s / 60.0,
            c1(self.rezerva_min),
            self.stupen_max,
            self.pady_hyfy,
            self.restarty_hyfy,
            self.behu_s / 3600.0,
            self.vypadkov
        )
    }
}

/// Verzia jadra Linux (`/proc/sys/kernel/osrelease`).
pub fn verzia_jadra() -> String {
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join("_"))
        .unwrap_or_else(|_| "-".into())
}

/// Posledný riadok diagnostiky úložiska.
pub fn ulozisko() -> Option<String> {
    crate::posledna_sanca::zamkni(&ULOZISKO).clone()
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn datum_z_dni() {
        assert_eq!(datum(0), "1970-01-01");
        assert_eq!(datum(20_805), "2026-12-18");
    }

    #[test]
    fn suhrn_dna_po_polnoci() {
        let mut z = ZdravieDna::novy();
        let den = 20_805 * 86_400;
        let mut out = Vec::new();
        for i in 0..(86_400 / 30) {
            let v = Vzorka {
                dt_s: 30.0,
                teplota: Some(if i < 60 { 56.0 } else { 48.0 }),
                ciel: 55.0,
                zberac: !(100..110).contains(&i),
                miestne_s: Some(den + i as i64 * 30),
                rezerva: Some(5.0),
                stupen: 0,
            };
            if i == 50 {
                z.riadky(&["HYFA stav_hyfy udalost=pad signal=11 bezala_min=42".to_string()]);
            }
            out.extend(z.krok(
                &v,
                "abc123",
                "6.18.0",
                Some("HYFA ulozisko odporucanie=ziadne chyby_io=0 x=1"),
            ));
        }
        assert!(out.is_empty());
        let v = Vzorka {
            dt_s: 30.0,
            teplota: Some(48.0),
            ciel: 55.0,
            zberac: true,
            miestne_s: Some(den + 86_400),
            ..Vzorka::default()
        };
        let r = z
            .krok(&v, "abc123", "6.18.0", Some("HYFA ulozisko odporucanie=ziadne chyby_io=0"))
            .expect("súhrn");
        assert!(r.starts_with("HYFA zdravie den=2026-12-18 t_min=48.0"), "{r}");
        assert!(r.contains("t_max=56.0 nad_cielom_min=30") && r.contains("pady_hyfy=1"), "{r}");
        assert!(
            r.contains("vypadky_zberaca=1") && r.contains("ulozisko=ziadne chyby_io=0 verzia=abc123"),
            "{r}"
        );
        // nový deň začína odznova
        assert!(z.riadok("a", "b", None).contains("pady_hyfy=0"));
    }
}
