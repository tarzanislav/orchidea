//! **H497 (S2 kontroly H496, vlastník 31. 12.: „obrazovky trhajú pri vykresľovaní“) – prenos po zatmení.** Domov
//! kopíruje hotový obraz priamo do snímky, ktorú televízor práve číta riadok po riadku; keď sa kópia a čítanie
//! stretli, polovica obrazu bola stará a polovica nová (zlom). Veľký prenos preto počká na začiatok obnovenia
//! (zatmenie – najviac jedna snímka, 16,7 ms) a kopíruje zhora nadol: kópia (02: 3 až 8 ms) je stále pred čítaním.
//! Kópia dlhšia ako snímka (4K) by čítaniu neutiekla – začne 2 ms po zatmení a ide celá za ním.
//!
//! Malý výrez (rámik, menu, pár kariet) nečaká – zlom na ňom nevidno a odozva je dôležitejšia. Ovládač bez udalosti
//! obnovenia (vypnutý výstup, simpledrm) čakanie po dvoch neúspechoch vypne. V pokoji sa nečaká nič – udalosť si
//! Domov pýta len pred prenosom.
//!
//! **Dva zásobníky** s prepnutím celej snímky zatiaľ nie: na meson a vc4 by bolo treba dvojnásobok pamäte snímky
//! (+8,3 MB, pri 4K +33 MB), dokresľovanie zmien do oboch a preveriť súbeh s rovinou šetriča, obrazom štartu
//! (H378) a odovzdaním obrazovky prehrávaču (H122) na každej krabičke.

use crate::kms::Kms;
use std::time::{Duration, Instant};

/// Najdlhšie čakanie na zatmenie (24 Hz režim má snímku 41,7 ms – tam sa radšej kreslí hneď).
const NAJVIAC_MS: u64 = 20;
/// Od zatmenia menej ako toto – netreba čakať na ďalšie (viac výrezov jedného kroku).
const ESTE_PO_ZATMENI: Duration = Duration::from_millis(2);
/// Snímka 60 Hz: dlhšia kópia ide za čítaním, nie pred ním.
const SNIMKA: Duration = Duration::from_micros(16_000);
const ZA_CITANIM: Duration = Duration::from_millis(2);
/// Po toľkých neúspechoch za sebou sa už nečaká.
const NAJVIAC_NEUSPECHOV: u8 = 2;

/// Čakanie na zatmenie pred veľkým prenosom.
#[derive(Debug, Default)]
pub(super) struct Zatmenie {
    posledne: Option<Instant>,
    neuspechov: u8,
    /// ako dlho trvala posledná kópia celej obrazovky
    kopia: Duration,
}

/// Oplatí sa čakať? Prenos aspoň štvrtiny snímky.
fn velky(bodov: usize, snimka: usize) -> bool {
    bodov * 4 >= snimka
}

impl Zatmenie {
    /// Pred prenosom `bodov` bodov do snímky so `snimka` bodmi.
    pub(super) fn pred_prenosom(&mut self, kms: &mut Kms, bodov: usize, snimka: usize) {
        if !velky(bodov, snimka) {
            return;
        }
        self.pred(Instant::now(), || kms.cakaj_zatmenie(NAJVIAC_MS).unwrap_or(false), std::thread::sleep);
    }

    fn pred(&mut self, teraz: Instant, cakaj: impl FnOnce() -> bool, spi: impl FnOnce(Duration)) {
        if self.neuspechov >= NAJVIAC_NEUSPECHOV
            || self.posledne.is_some_and(|t| teraz.saturating_duration_since(t) < ESTE_PO_ZATMENI)
        {
            return;
        }
        if !cakaj() {
            self.neuspechov += 1;
            return;
        }
        self.neuspechov = 0;
        if self.kopia > SNIMKA {
            spi(ZA_CITANIM);
        }
        self.posledne = Some(Instant::now());
    }

    /// Kópia trvala `trvala`.
    pub(super) fn po_prenose(&mut self, bodov: usize, snimka: usize, trvala: Duration) {
        if bodov >= snimka {
            self.kopia = trvala;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h497_male_vyrezy_necakaju() {
        let snimka = 1920 * 1080;
        assert!(velky(snimka, snimka) && velky(1920 * 270, snimka));
        assert!(!velky(300 * 450, snimka) && !velky(420 * 1080, snimka));
    }

    /// Ovládač bez udalosti obnovenia: po dvoch neúspechoch sa už nečaká; viac výrezov po jednom zatmení čaká raz;
    /// kópia dlhšia ako snímka začne až za čítaním.
    #[test]
    fn h497_cakanie_na_zatmenie() {
        let volani = std::cell::Cell::new(0);
        let cakaj = |ok: bool| {
            volani.set(volani.get() + 1);
            ok
        };
        let mut z = Zatmenie::default();
        for _ in 0..5 {
            z.pred(Instant::now(), || cakaj(false), |_| panic!("bez zatmenia"));
        }
        assert_eq!(volani.replace(0), 2);
        let mut z = Zatmenie::default();
        z.pred(Instant::now(), || cakaj(true), |_| panic!("krátka kópia"));
        z.pred(Instant::now(), || cakaj(true), |_| panic!("krátka kópia"));
        assert_eq!(volani.replace(0), 1, "druhý výrez hneď za prvým");
        let mut z = Zatmenie::default();
        z.po_prenose(10, 100, Duration::from_millis(30));
        assert_eq!(z.kopia, Duration::ZERO, "výrez nič nehovorí o celej obrazovke");
        z.po_prenose(100, 100, Duration::from_millis(30));
        let spal = std::cell::Cell::new(false);
        z.pred(Instant::now(), || cakaj(true), |d| spal.set(d == ZA_CITANIM));
        assert!(spal.get());
    }
}
