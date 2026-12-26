//! **Fronta C bod 7 (C, 25. 12. 2026; posudok Fable 25. 12. – „časovač vypnutia: o 30 minút, po tomto filme“) –
//! časovač vypnutia u správcu systému.**
//!
//! Model, okno, texty a riadky sú v `orchidea_tv::casovac`; tu je len hostiteľ: časovač beží **u správcu systému**
//! (proces 1), nie v Domove – Domov počas filmu, IPTV a rádia čaká vo vnorených slučkách prehrávania a správca beží
//! vždy (aj pri zhasnutom obraze a počas hybridu).
//!
//! - Domov pošle voľbu z Nastavení (`CASOVAC 30`, `CASOVAC po_filme`, `CASOVAC zrus`) a OK na upozornení
//!   (`CASOVAC predlz`). **Brána H318:** voľbu a predĺženie prijme len od človeka (Hýfa krabičku cez časovač neuspí –
//!   riadok od robota sa zahodí a zapíše).
//! - **Posledná minúta:** správca pošle Domovu `CASOVAC_UPOZORNENIE <s>` (Domov ukáže panel, keď má obrazovku; počas
//!   filmu panel zatiaľ nie – vypnutie platí aj tak, okno nad filmom je v OSD prehrávača – rozhoduje A).
//! - **Koniec:** pohotovosť ako po „Vypnúť“ (`Vypnutie::casovac_krok` – film sa zastaví, TV do pohotovosti podľa `cec=`)
//!   a Domovu `CASOVAC_ZRUSENY` (riadok v Nastaveniach ukáže Vypnutý).
//! - **Po skončení filmu:** keď Domov prestane prehrávať (`PREHRAVANIE 0` – koniec aj Späť), začne sa posledná
//!   minúta s upozornením (OK = ešte 15 minút).
//! - Nič sa neukladá – po reštarte je časovač vypnutý. Budenie: správca sa zobudí len na začiatok poslednej minúty
//!   a na koniec (`termin`) – žiadny tik (chladný systém).

use orchidea_tv::casovac::{Casovac, KrokCasovaca, PrikazCasovaca, RIADOK_UPOZORNENIE, RIADOK_ZRUSENY};
use std::time::{Duration, Instant};

/// Čo má správca urobiť.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Vystup {
    /// riadok Domovu
    Domovu(String),
    /// riadok do denníka (aj zberaču)
    Dennik(String),
    /// uspať krabičku (`Vypnutie::casovac`)
    Vypnut,
}

/// Časovač vypnutia u správcu: model z `orchidea_tv` na monotónnych hodinách (ms od vzniku).
#[derive(Debug)]
pub struct CasovacVypnutia {
    c: Casovac,
    zaciatok: Instant,
    film: bool,
}

impl CasovacVypnutia {
    pub fn novy(teraz: Instant) -> CasovacVypnutia {
        CasovacVypnutia { c: Casovac::default(), zaciatok: teraz, film: false }
    }

    fn ms(&self, t: Instant) -> u64 {
        t.saturating_duration_since(self.zaciatok).as_millis() as u64
    }

    /// Príkaz z riadku Domova; `od_cloveka` = brána H318 (posledné stlačenie bolo od človeka).
    pub fn prikaz(&mut self, p: PrikazCasovaca, od_cloveka: bool, teraz: Instant) -> Vec<Vystup> {
        if !od_cloveka {
            return vec![Vystup::Dennik(format!("CASOVAC {p:?} zahodené – nie od človeka (brána H318)"))];
        }
        let t = self.ms(teraz);
        match p {
            PrikazCasovaca::Nastav(v) => {
                self.c.nastav(v, t);
                vec![Vystup::Dennik(format!("CASOVAC nastavený: {}", popis(v)))]
            }
            PrikazCasovaca::Predlz => {
                self.c.predlz(t);
                vec![Vystup::Dennik(format!(
                    "CASOVAC predĺžený o {} min",
                    orchidea_tv::casovac::PREDLZENIE_MIN
                ))]
            }
        }
    }

    /// Domov prehráva / neprehráva (`PREHRAVANIE 1|0`): pri prechode na „neprehráva“ koniec filmu.
    pub fn film(&mut self, prehrava: bool, teraz: Instant) {
        if self.film && !prehrava {
            let t = self.ms(teraz);
            self.c.koniec_filmu(t);
        }
        self.film = prehrava;
    }

    /// Krabička je v pohotovosti (vypol ju človek alebo časovač): časovač sa zruší – po prebudení by inak krabičku
    /// neskôr nečakane uspal.
    pub fn zrus(&mut self) -> Vec<Vystup> {
        if self.c.volba().is_none() {
            return Vec::new();
        }
        self.c.zrus();
        vec![Vystup::Dennik("CASOVAC zrušený – pohotovosť".into()), Vystup::Domovu(RIADOK_ZRUSENY.into())]
    }

    /// Kedy sa má správca najneskôr zobudiť (začiatok poslednej minúty, koniec); `None` = nič nečaká.
    pub fn termin(&self, teraz: Instant) -> Option<Instant> {
        self.c.dalsie_zobudenie_ms(self.ms(teraz)).map(|ms| teraz + Duration::from_millis(ms))
    }

    /// Krok v čase `teraz`: upozornenie Domovu, na konci vypnutie.
    pub fn krok(&mut self, teraz: Instant) -> Vec<Vystup> {
        match self.c.krok(self.ms(teraz)) {
            KrokCasovaca::Nic => Vec::new(),
            KrokCasovaca::Upozornit { zostava_s } => vec![
                Vystup::Domovu(format!("{RIADOK_UPOZORNENIE} {zostava_s}")),
                Vystup::Dennik(format!("CASOVAC upozornenie – vypnutie o {zostava_s} s")),
            ],
            KrokCasovaca::Vypnut => vec![
                Vystup::Dennik("CASOVAC čas vypršal – pohotovosť".into()),
                Vystup::Domovu(RIADOK_ZRUSENY.into()),
                Vystup::Vypnut,
            ],
        }
    }
}

fn popis(v: Option<orchidea_tv::casovac::VolbaCasovaca>) -> String {
    use orchidea_tv::casovac::VolbaCasovaca;
    match v {
        None => "vypnutý".into(),
        Some(VolbaCasovaca::Minuty(m)) => format!("o {m} min"),
        Some(VolbaCasovaca::PoFilme) => "po skončení filmu".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orchidea_tv::casovac::{
        PrikazCasovaca as P, VolbaCasovaca as V, prikaz_z_riadku, upozornenie_z_riadku,
    };

    const MIN: Duration = Duration::from_secs(60);

    fn domovu(v: &[Vystup]) -> Vec<&str> {
        v.iter()
            .filter_map(|x| match x {
                Vystup::Domovu(r) => Some(r.as_str()),
                _ => None,
            })
            .collect()
    }

    /// 30 minút: správca spí do poslednej minúty, upozorní Domov raz, na konci uspí a Domovu povie „zrušený“.
    #[test]
    fn c7_casovac_u_spravcu_minuty() {
        let t0 = Instant::now();
        let mut c = CasovacVypnutia::novy(t0);
        assert_eq!(c.termin(t0), None, "vypnutý – žiadne budenie");
        c.prikaz(P::Nastav(Some(V::Minuty(30))), true, t0);
        assert_eq!(c.termin(t0), Some(t0 + 29 * MIN));
        assert!(c.krok(t0 + 10 * MIN).is_empty());
        let v = c.krok(t0 + 29 * MIN);
        assert_eq!(domovu(&v), ["CASOVAC_UPOZORNENIE 60"]);
        assert_eq!(upozornenie_z_riadku(domovu(&v)[0]), Some(60), "Domov riadok prečíta");
        assert!(c.krok(t0 + 29 * MIN + Duration::from_secs(1)).is_empty(), "upozornenie raz");
        assert_eq!(c.termin(t0 + 29 * MIN), Some(t0 + 30 * MIN));
        let v = c.krok(t0 + 30 * MIN);
        assert!(v.contains(&Vystup::Vypnut));
        assert_eq!(domovu(&v), [RIADOK_ZRUSENY]);
        assert_eq!(c.termin(t0 + 30 * MIN), None);
        assert!(c.krok(t0 + 40 * MIN).is_empty(), "po vypnutí nič");
    }

    /// Brána H318: voľba ani predĺženie od robota neplatí; predĺženie od človeka posunie koniec.
    #[test]
    fn c7_casovac_u_spravcu_brana_a_predlzenie() {
        let t0 = Instant::now();
        let mut c = CasovacVypnutia::novy(t0);
        let v = c.prikaz(prikaz_z_riadku("CASOVAC 15").unwrap(), false, t0);
        assert!(matches!(&v[..], [Vystup::Dennik(r)] if r.contains("H318")));
        assert_eq!(c.termin(t0), None, "od robota sa nenastaví");
        c.prikaz(P::Nastav(Some(V::Minuty(15))), true, t0);
        c.krok(t0 + 14 * MIN);
        c.prikaz(P::Predlz, false, t0 + 14 * MIN);
        assert!(c.krok(t0 + 15 * MIN).contains(&Vystup::Vypnut), "predĺženie od robota nie");
        c.prikaz(P::Nastav(Some(V::Minuty(15))), true, t0);
        c.krok(t0 + 14 * MIN);
        c.prikaz(P::Predlz, true, t0 + 14 * MIN + Duration::from_secs(30));
        assert!(c.krok(t0 + 15 * MIN).is_empty(), "predĺžené");
        assert_eq!(c.termin(t0 + 15 * MIN), Some(t0 + 28 * MIN + Duration::from_secs(30)));
        c.prikaz(P::Nastav(None), true, t0 + 16 * MIN);
        assert_eq!(c.termin(t0 + 16 * MIN), None, "zrušený");
        assert!(c.zrus().is_empty(), "nič nebeží – nič");
        c.prikaz(P::Nastav(Some(V::Minuty(60))), true, t0);
        assert_eq!(domovu(&c.zrus()), [RIADOK_ZRUSENY], "pohotovosť zruší");
        assert_eq!(c.termin(t0), None);
    }

    /// Po skončení filmu: kým film beží, nič; koniec prehrávania → upozornenie hneď, o minútu vypnutie.
    #[test]
    fn c7_casovac_u_spravcu_po_filme() {
        let t0 = Instant::now();
        let mut c = CasovacVypnutia::novy(t0);
        c.prikaz(P::Nastav(Some(V::PoFilme)), true, t0);
        c.film(false, t0);
        assert_eq!(c.termin(t0), None, "bez filmu nič");
        c.film(true, t0 + MIN);
        assert!(c.krok(t0 + 90 * MIN).is_empty());
        c.film(false, t0 + 100 * MIN);
        assert_eq!(domovu(&c.krok(t0 + 100 * MIN)), ["CASOVAC_UPOZORNENIE 60"]);
        assert!(c.krok(t0 + 101 * MIN).contains(&Vystup::Vypnut));
    }
}
