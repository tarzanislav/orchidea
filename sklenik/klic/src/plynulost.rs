//! **H351 – plynulosť filmu po úsekoch** (posudok poradcu 21. 12.: porovnanie 23,976 Hz, 60 Hz a 23,976 Hz bez
//! zvuku na 02 s tým istým filmom). Každých [`USEK`] riadok:
//!
//! ```text
//! FILM_PLYNULOST_USEK cas_s=<s> obnova=<Hz> vynechanych=<n> opakovanych=<n> skratenych=<n> odlozenych=<n> bez_snimky=<n> neprijatych=<n> odchylka_ms=<priemer úseku>/<najviac od štartu> cakajucich_min=<n|-> obnov_viac_udalosti=<n> skokov_hodin=<n> kolo_najviac_ms=<n>   (H351)
//! ```
//!
//! - počty sú za úsek (rozdiel oproti začiatku úseku), `odchylka_ms` priemer nástupu snímky voči hodinám za úsek
//!   a najväčšia absolútna od štartu filmu (jadro prehrávania drží len súhrn);
//! - `cakajucich_min` – najmenej dekódovaných snímok čakajúcich v jadre prehrávania pri obnovení (pred výberom);
//!   0 = v tom obnovení nebola žiadna snímka vopred (neskorá snímka);
//! - `obnov_viac_udalosti` – kolá, v ktorých obrazovka naraz hlásila viac udalostí obnovenia (spracuje sa len
//!   posledná – zmeškané obnovenie);
//! - `skokov_hodin` – skoky hodín zo zvuku (`media::hodiny`, podtečenie); `kolo_najviac_ms` – najdlhšie kolo slučky
//!   mimo čakania.

use orchidea_media::hodiny::StatistikaSynchronizacie;
use std::time::{Duration, Instant};

/// Dĺžka úseku.
pub const USEK: Duration = Duration::from_secs(10);

/// Počty z prehrávača, ktoré nie sú v štatistike synchronizácie.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pocty {
    pub bez_snimky: u64,
    pub neprijatych: u64,
    pub skokov_hodin: u64,
}

/// Úsek merania plynulosti.
#[derive(Debug, Clone)]
pub struct UsekPlynulosti {
    od: Instant,
    sync: StatistikaSynchronizacie,
    pocty: Pocty,
    cakajucich_min: Option<usize>,
    obnov_viac: u64,
    kolo_najviac: Duration,
}

impl UsekPlynulosti {
    pub fn novy(teraz: Instant, sync: StatistikaSynchronizacie, pocty: Pocty) -> UsekPlynulosti {
        UsekPlynulosti {
            od: teraz,
            sync,
            pocty,
            cakajucich_min: None,
            obnov_viac: 0,
            kolo_najviac: Duration::ZERO,
        }
    }

    /// Obnovenie displeja: `cakajucich` snímok čaká v jadre prehrávania, `udalosti` udalostí naraz.
    pub fn obnova(&mut self, cakajucich: usize, udalosti: usize) {
        self.cakajucich_min = Some(self.cakajucich_min.map_or(cakajucich, |m| m.min(cakajucich)));
        self.obnov_viac += (udalosti > 1) as u64;
    }

    /// Kolo slučky mimo čakania.
    pub fn kolo(&mut self, praca: Duration) {
        self.kolo_najviac = self.kolo_najviac.max(praca);
    }

    /// Po [`USEK`] riadok za úsek a nový úsek; inak `None`.
    pub fn riadok(
        &mut self,
        teraz: Instant,
        obnova_hz: f64,
        sync: &StatistikaSynchronizacie,
        pocty: Pocty,
    ) -> Option<String> {
        let cas = teraz.saturating_duration_since(self.od);
        if cas < USEK {
            return None;
        }
        let a = &self.sync;
        let zobrazenych = sync.zobrazenych.saturating_sub(a.zobrazenych);
        let sucet = sync.sucet_odchylok_ns - a.sucet_odchylok_ns;
        let priemer_ms = if zobrazenych == 0 { 0.0 } else { sucet as f64 / zobrazenych as f64 / 1e6 };
        let r = format!(
            "FILM_PLYNULOST_USEK cas_s={:.1} obnova={obnova_hz:.3} vynechanych={} opakovanych={} skratenych={} \
             odlozenych={} bez_snimky={} neprijatych={} odchylka_ms={priemer_ms:.1}/{:.1} cakajucich_min={} \
             obnov_viac_udalosti={} skokov_hodin={} kolo_najviac_ms={} (H351)",
            cas.as_secs_f64(),
            sync.vynechanych.saturating_sub(a.vynechanych),
            sync.opakovanych.saturating_sub(a.opakovanych),
            sync.skratenych.saturating_sub(a.skratenych),
            sync.odlozenych.saturating_sub(a.odlozenych),
            pocty.bez_snimky.saturating_sub(self.pocty.bez_snimky),
            pocty.neprijatych.saturating_sub(self.pocty.neprijatych),
            sync.najvacsia_odchylka_ns as f64 / 1e6,
            self.cakajucich_min.map_or("-".into(), |m| m.to_string()),
            self.obnov_viac,
            pocty.skokov_hodin.saturating_sub(self.pocty.skokov_hodin),
            self.kolo_najviac.as_millis(),
        );
        *self = UsekPlynulosti::novy(teraz, *sync, pocty);
        Some(r)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h351_usek_plynulosti() {
        let t0 = Instant::now();
        let s0 = StatistikaSynchronizacie { zobrazenych: 100, vynechanych: 1, ..Default::default() };
        let mut u = UsekPlynulosti::novy(t0, s0, Pocty { bez_snimky: 5, neprijatych: 0, skokov_hodin: 1 });
        u.obnova(3, 1);
        u.obnova(0, 2);
        u.obnova(2, 1);
        u.kolo(Duration::from_millis(7));
        u.kolo(Duration::from_millis(3));
        let s1 = StatistikaSynchronizacie {
            zobrazenych: 340,
            vynechanych: 4,
            opakovanych: 2,
            skratenych: 6,
            odlozenych: 1,
            sucet_odchylok_ns: 240 * 2_000_000,
            najvacsia_odchylka_ns: 16_700_000,
            ..Default::default()
        };
        let p1 = Pocty { bez_snimky: 365, neprijatych: 1, skokov_hodin: 1 };
        assert_eq!(u.riadok(t0 + Duration::from_secs(9), 59.94, &s1, p1), None, "pred 10 s nič");
        assert_eq!(
            u.riadok(t0 + Duration::from_secs(10), 59.94, &s1, p1).unwrap(),
            "FILM_PLYNULOST_USEK cas_s=10.0 obnova=59.940 vynechanych=3 opakovanych=2 skratenych=6 odlozenych=1 \
             bez_snimky=360 neprijatych=1 odchylka_ms=2.0/16.7 cakajucich_min=0 obnov_viac_udalosti=1 \
             skokov_hodin=0 kolo_najviac_ms=7 (H351)"
        );
        // nový úsek od nuly
        let r = u.riadok(t0 + Duration::from_secs(20), 59.94, &s1, p1).unwrap();
        assert!(
            r.contains(" vynechanych=0 ")
                && r.contains("cakajucich_min=- ")
                && r.contains("kolo_najviac_ms=0 ")
        );
    }
}
