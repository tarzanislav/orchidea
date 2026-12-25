//! **Súhrn posunov za film (vlákno B, 25. 12. 2026)** – úloha „rýchlejšie pretáčanie“ (postreh vlastníka 25. 12.:
//! „pretáčanie ide pomaly, dá sa zrýchliť“). Kľúč u používateľa (`rezim=pouzivatel`) nemá denník, len čiernu
//! skrinku, a tá riadky `FILM_POSUN*` nezapisuje (A, 25. 12. [F] na kľúči 02). Preto jeden riadok za film:
//!
//! ```text
//! FILM_POSUN_SUHRN posunov=<n> obraz_med_ms=<n|-> obraz_p90_ms=<n|-> obraz_max_ms=<n|-> vpred=<n>
//!   vpred_med_ms=<n|-> vzad=<n> vzad_med_ms=<n|-> klucova=<n> presny=<n> zbierane=<n> pokoj_ms=<n> prerusenych=<n>
//! ```
//!
//! - `obraz_*` – od vykonania posunu (po pokoji zbierania stlačení) po prvú novú snímku dekodéra na obrazovke:
//!   reštart dekodéra, čakanie na údaje (HLS segment zo siete), dekódovanie od kľúčovej snímky po cieľ. Medián,
//!   90. percentil (najbližšia hodnosť) a najdlhší.
//! - `vpred` / `vzad` – smer podľa polohy pred posunom (posun bez známej polohy len v `posunov`).
//! - `klucova` – posun na kľúčovú snímku pri cieli (súbor s indexom, H195), `presny` – dekódovanie od kľúčovej snímky
//!   s vynechaním snímok pred cieľom (HLS, pauza).
//! - `zbierane` – posuny zo stlačení pretáčania; pred nimi sa čaká na pokoj bez stlačenia
//!   ([`crate::pretacanie::POKOJ`] = `pokoj_ms`): človek čaká `pokoj_ms` + `obraz_ms` (OK počas pretáčania ide
//!   hneď, ráta sa tiež). Presný cieľ z OSD a Pokračovať po spánku dekodéra nie sú zbierané.
//! - `prerusenych` – posun, po ktorom ďalší posun (alebo koniec filmu) prišiel skôr ako nová snímka.
//!
//! Len čísla – riadok prejde filtrom súkromia čiernej skrinky nezmenený (najviac 240 znakov).

use std::time::{Duration, Instant};

/// Posun, ktorý čaká na prvú novú snímku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cakajuci {
    od: Instant,
    vpred: Option<bool>,
}

/// Súhrn posunov jedného filmu (časy v ms).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SuhrnPosunov {
    cakajuci: Option<Cakajuci>,
    posunov: u32,
    obraz_ms: Vec<u32>,
    vpred_ms: Vec<u32>,
    vzad_ms: Vec<u32>,
    vpred: u32,
    vzad: u32,
    kluc: u32,
    presny: u32,
    zbierane: u32,
    prerusenych: u32,
    pokoj_ms: u32,
}

/// Najviac zapamätaných časov za film (dlhý film s tisíckami posunov nezaberie pamäť).
const NAJVIAC_CASOV: usize = 4096;

impl SuhrnPosunov {
    /// Posun sa vykonal: `vpred` = smer (cieľ ≥ poloha pred posunom; `None` = poloha neznáma), `kluc` = na kľúčovú
    /// snímku pri cieli (inak presný), `zbierane` = čakal na pokoj pretáčania `pokoj`. Predošlý posun bez novej
    /// snímky sa ráta ako prerušený.
    pub fn posun(
        &mut self,
        teraz: Instant,
        vpred: Option<bool>,
        kluc: bool,
        zbierane: bool,
        pokoj: Duration,
    ) {
        if self.cakajuci.take().is_some() {
            self.prerusenych += 1;
        }
        self.posunov += 1;
        match vpred {
            Some(true) => self.vpred += 1,
            Some(false) => self.vzad += 1,
            None => {}
        }
        if kluc {
            self.kluc += 1;
        } else {
            self.presny += 1;
        }
        if zbierane {
            self.zbierane += 1;
            self.pokoj_ms = ms(pokoj);
        }
        self.cakajuci = Some(Cakajuci { od: teraz, vpred });
    }

    /// Nová snímka dekodéra je na obrazovke – ak čaká posun, zapíše sa jeho čas.
    pub fn snimka(&mut self, teraz: Instant) {
        let Some(c) = self.cakajuci.take() else { return };
        let t = ms(teraz.saturating_duration_since(c.od));
        if self.obraz_ms.len() < NAJVIAC_CASOV {
            self.obraz_ms.push(t);
            match c.vpred {
                Some(true) => self.vpred_ms.push(t),
                Some(false) => self.vzad_ms.push(t),
                None => {}
            }
        }
    }

    /// Riadok na konci filmu (`None` = žiadny posun). Posun, ktorý ešte čaká na snímku, je prerušený.
    pub fn riadok(&self) -> Option<String> {
        if self.posunov == 0 {
            return None;
        }
        let prerusenych = self.prerusenych + u32::from(self.cakajuci.is_some());
        let mut o = self.obraz_ms.clone();
        o.sort_unstable();
        Some(format!(
            "FILM_POSUN_SUHRN posunov={} obraz_med_ms={} obraz_p90_ms={} obraz_max_ms={} vpred={} vpred_med_ms={} \
             vzad={} vzad_med_ms={} klucova={} presny={} zbierane={} pokoj_ms={} prerusenych={prerusenych}",
            self.posunov,
            cislo(percentil(&o, 50)),
            cislo(percentil(&o, 90)),
            cislo(o.last().copied()),
            self.vpred,
            cislo(median(&self.vpred_ms)),
            self.vzad,
            cislo(median(&self.vzad_ms)),
            self.kluc,
            self.presny,
            self.zbierane,
            self.pokoj_ms,
        ))
    }
}

fn ms(d: Duration) -> u32 {
    d.as_millis().min(u128::from(u32::MAX)) as u32
}

fn cislo(v: Option<u32>) -> String {
    v.map_or("-".into(), |v| v.to_string())
}

/// Percentil `p` (0–100) zoradených hodnôt metódou najbližšej hodnosti (hodnosť ⌈p/100 · n⌉, najmenej 1).
fn percentil(zoradene: &[u32], p: u32) -> Option<u32> {
    let n = zoradene.len();
    if n == 0 {
        return None;
    }
    let hodnost = (p as usize * n).div_ceil(100).max(1);
    zoradene.get(hodnost - 1).copied()
}

fn median(v: &[u32]) -> Option<u32> {
    let mut z = v.to_vec();
    z.sort_unstable();
    percentil(&z, 50)
}

#[cfg(test)]
mod skusky {
    use super::*;

    const POKOJ: Duration = Duration::from_millis(800);

    /// Bez posunu žiadny riadok; snímka bez čakajúceho posunu nič nemení.
    #[test]
    fn bez_posunu_nic() {
        let mut s = SuhrnPosunov::default();
        s.snimka(Instant::now());
        assert_eq!(s.riadok(), None);
    }

    /// Posuny vpred/vzad, kľúčové a presné, prerušený posun a posun na konci filmu bez snímky.
    #[test]
    fn suhrn_za_film() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut s = SuhrnPosunov::default();
        // vpred, presný (HLS), zbierané: 2 400 ms do snímky
        s.posun(ms(0), Some(true), false, true, POKOJ);
        s.snimka(ms(2400));
        s.snimka(ms(2500)); // ďalšia snímka nič
        // vzad, presný: prerušený ďalším posunom
        s.posun(ms(10_000), Some(false), false, true, POKOJ);
        // vzad, presný z OSD (nie zbierané): 900 ms
        s.posun(ms(10_300), Some(false), false, false, POKOJ);
        s.snimka(ms(11_200));
        // vpred, kľúčová snímka (súbor s indexom): 300 ms
        s.posun(ms(20_000), Some(true), true, true, POKOJ);
        s.snimka(ms(20_300));
        // poloha neznáma: 8 000 ms
        s.posun(ms(30_000), None, false, false, POKOJ);
        s.snimka(ms(38_000));
        // koniec filmu skôr ako snímka
        s.posun(ms(40_000), Some(true), false, true, POKOJ);
        let r = s.riadok().unwrap();
        assert_eq!(
            r,
            "FILM_POSUN_SUHRN posunov=6 obraz_med_ms=900 obraz_p90_ms=8000 obraz_max_ms=8000 vpred=3 \
             vpred_med_ms=300 vzad=2 vzad_med_ms=900 klucova=1 presny=5 zbierane=4 pokoj_ms=800 prerusenych=2"
        );
        assert!(r.chars().count() <= 240);
        // čierna skrinka: dôležitý riadok, filter súkromia ho nemení
        assert!(crate::cierna_skrinka::je_dolezity(&r));
        assert_eq!(crate::cierna_skrinka::cisti(&r), r);
    }

    /// Percentil najbližšej hodnosti: medián z 1, 2, 3, 4 = 2; 90. percentil z 10 hodnôt = 9. hodnota.
    #[test]
    fn percentily() {
        assert_eq!(percentil(&[], 50), None);
        assert_eq!(percentil(&[7], 90), Some(7));
        assert_eq!(percentil(&[1, 2, 3, 4], 50), Some(2));
        let d: Vec<u32> = (1..=10).collect();
        assert_eq!(percentil(&d, 90), Some(9));
        assert_eq!(percentil(&d, 100), Some(10));
        assert_eq!(median(&[5, 1, 3]), Some(3));
    }
}
