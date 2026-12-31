//! **H497 (vlastník 31. 12. 2026: „niekedy musím kliknúť dvakrát na položku … nepáči sa mi taká odozva“) – ovládanie
//! krabičky** podľa nezávislej kontroly H496. Cesta stlačenia: prijímač IR (vlastník ovláda X96 ovládačom krabičky),
//! klávesnica USB alebo CEC → správca systému → rúra → Domov → obraz. Moduly:
//!
//! - [`ir`] – stlačenia z prijímača IR (NEC): podržané OK nikdy nie sú dve, krátke druhé OK sa nestratí, podržaná
//!   šípka pokračuje aj po stratenom kóde;
//! - [`budik`] – odpoveď Domova zobudí správcu systému hneď (predtým až o 0 až 1 s);
//! - [`spravca`] – strana správcu systému: výkon pri stlačení, počty a riadok `OVLADANIE cast=vstup`;
//! - [`brana`] – strana Domova: OK, ▶ a Späť stlačené skôr, než človek videl terajšiu obrazovku, sa na nej
//!   nevykonajú; odozva, počty a riadok `OVLADANIE cast=obraz`;
//! - [`cec`] – podržané tlačidlo ovládača televízora bez `<User Control Released>`.
//!
//! **Čas stlačenia** ide s klávesom: správca pridá k riadku pre Domov ` t=<ms>` (`CLOCK_MONOTONIC`, spoločné pre
//! oba procesy – [`s_casom`], [`oddel_cas`]). Do denníka idú len počty a časy – nikdy klávesy, názvy ani tituly.

#[cfg(target_pointer_width = "64")]
pub mod brana;
pub mod budik;
pub mod cec;
pub mod ir;
pub mod spravca;

use std::time::{Duration, Instant};

/// Predpona riadku so súhrnom (zoznam dôležitých riadkov čiernej skrinky).
pub const PREDPONA: &str = "OVLADANIE";
/// Súhrn najviac raz za tento čas – a len keď sa medzitým niečo stláčalo.
pub const SUHRN_PO: Duration = Duration::from_secs(600);

/// Monotónny čas v ms (`CLOCK_MONOTONIC` – rovnaký v správcovi systému aj v Domove).
pub fn teraz_ms() -> u64 {
    (crate::sys::monotonny_ns().max(0) / 1_000_000) as u64
}

/// Riadok pre Domov s časom stlačenia (`KLAVES 28 t=123456`).
pub fn s_casom(riadok: &str, cas_ms: u64) -> String {
    format!("{riadok} t={cas_ms}")
}

/// Riadok bez času stlačenia a čas stlačenia (podľa `teraz_ms` a `teraz`); riadok bez času alebo s nezmyselným
/// časom (z budúcnosti, starší ako minúta) – `None`.
pub fn oddel_cas(riadok: &str, teraz_ms: u64, teraz: Instant) -> (&str, Option<Instant>) {
    let r = riadok.trim_end();
    let Some((zaciatok, cas)) = r.rsplit_once(" t=") else { return (r, None) };
    let Ok(ms) = cas.parse::<u64>() else { return (r, None) };
    let vek = teraz_ms.checked_sub(ms).filter(|v| *v <= 60_000);
    (zaciatok, vek.and_then(|v| teraz.checked_sub(Duration::from_millis(v))))
}

/// Najviac hodnôt pre percentily jedného súhrnu (10 min mačkania; ďalšie menia len maximum).
const NAJVIAC_HODNOT: usize = 512;

/// Časy (ms) jedného súhrnu – p50, p95 a najviac.
#[derive(Debug, Default, Clone)]
pub struct Casy {
    hodnoty: Vec<u32>,
    najviac: u32,
}

impl Casy {
    pub fn pridaj(&mut self, ms: u128) {
        let ms = ms.min(u128::from(u32::MAX)) as u32;
        self.najviac = self.najviac.max(ms);
        if self.hodnoty.len() < NAJVIAC_HODNOT {
            self.hodnoty.push(ms);
        }
    }

    /// `p50/p95/najviac`; bez hodnôt `-`.
    pub fn text(&self) -> String {
        if self.hodnoty.is_empty() {
            return "-".into();
        }
        let mut v = self.hodnoty.clone();
        v.sort_unstable();
        let p = |x: usize| v[(v.len() * x / 100).min(v.len() - 1)];
        format!("{}/{}/{}", p(50), p(95), self.najviac)
    }
}

/// Číslo alebo `-`.
pub(crate) fn alebo_pomlcka(x: Option<impl std::fmt::Display>) -> String {
    x.map_or_else(|| "-".to_string(), |x| x.to_string())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h497_cas_stlacenia_v_riadku() {
        let t = Instant::now() + Duration::from_secs(100);
        let r = s_casom("KLAVES 28 4", 5_000);
        assert_eq!(r, "KLAVES 28 4 t=5000");
        assert_eq!(oddel_cas(&r, 5_120, t), ("KLAVES 28 4", Some(t - Duration::from_millis(120))));
        assert_eq!(oddel_cas("CEC 0", 5_120, t), ("CEC 0", None), "bez času");
        assert_eq!(oddel_cas("CEC 0 t=9000", 5_120, t), ("CEC 0", None), "z budúcnosti");
        assert_eq!(oddel_cas("CEC 0 t=1", 90_000, t), ("CEC 0", None), "starší ako minúta");
        assert_eq!(oddel_cas("OBRAZ zapnuty", 1, t), ("OBRAZ zapnuty", None));
    }

    #[test]
    fn h497_percentily() {
        let mut c = Casy::default();
        assert_eq!(c.text(), "-");
        for i in 1..=100u32 {
            c.pridaj(u128::from(i));
        }
        assert_eq!(c.text(), "51/96/100");
    }
}
