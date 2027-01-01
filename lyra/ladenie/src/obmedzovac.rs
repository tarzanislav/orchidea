//! **Obmedzovač skutočnej špičky** a **plynulé prechody** (krok L4 z H433, časť 3 – „nepoškodiť“).
//!
//! - **Strop −1 dBTP** (EBU R 128: špička nesmie prekročiť −1 dBTP): po preladení môžu špičky hlasnej orezanej
//!   nahrávky narásť o 5–9 dB (pokus 4 v návrhu). Obmedzovač s výhľadom [`VYHLAD_MS`]: požadovaný zisk z odhadu
//!   skutočnej špičky (4-násobné prevzorkovanie ako [`crate::hlasitost::MeracSpicky`]), **kĺzavé minimum** cez
//!   výhľad a **kĺzavý priemer** rovnakej dĺžky – v čase špičky je zisk vždy najviac požadovaný (všetky priemerované
//!   minimá špičku obsahujú), nábeh je hladký; uvoľnenie s časovou konštantou [`UVOLNENIE_MS`] (návrh podľa
//!   Giannoulis, Massberg, Reiss, JAES 60(6), 2012). Vnútorný strop je o [`REZERVA_DB`] nižší – zisk sa medzi
//!   vzorkami mierne mení.
//! - **Neplatné vzorky** (NaN, nekonečno z poškodeného rámca) sa pred spracovaním nahradia nulou – rekurzívne
//!   filtre ani zisk si chybu nezapamätajú.
//! - **Prechod** ([`Prechod`]): stlmenie [`PRECHOD_MS`] → zmena (zapnutie, vypnutie preladenia, iná stanica) →
//!   nábeh [`PRECHOD_MS`], obálka zvýšeného kosínusu – žiadne cvaknutie.

use std::collections::VecDeque;

use orchidea_jadro::matematika;

/// Výhľad obmedzovača.
pub const VYHLAD_MS: f64 = 5.0;
/// Uvoľnenie zisku (časová konštanta).
pub const UVOLNENIE_MS: f64 = 100.0;
/// Vnútorná rezerva pod stropom.
pub const REZERVA_DB: f64 = 0.2;
/// Dĺžka stlmenia aj nábehu prechodu.
pub const PRECHOD_MS: f64 = 30.0;

const TP_FAZ: usize = 4;
const TP_ODBOCIEK: usize = 12;
/// Index rámca v okolí, ktorého špička sa odhaduje (stred filtra; najnovší rámec má index 11, tento je o 5 starší).
const TP_ONESKORENIE: usize = TP_ODBOCIEK / 2;

/// Výhľad v rámcoch.
fn vyhlad(fs: f64) -> usize {
    ((VYHLAD_MS / 1000.0 * fs).round() as usize).max(1)
}

/// Obmedzovač skutočnej špičky prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct Obmedzovac {
    kanaly: usize,
    strop: f32,
    vyhlad: usize,
    uvolnenie: f32,
    filter: [[f32; TP_ODBOCIEK]; TP_FAZ],
    /// koľkokrát môže byť špička medzi vzorkami najviac vyššia než najvyššia vzorka
    najviac_filtra: f32,
    /// posledných TP_ODBOCIEK rámcov pre odhad špičky
    okolie: Vec<f32>,
    /// oneskorené vzorky (rámce) čakajúce na zisk
    oneskorene: VecDeque<f32>,
    /// kĺzavé minimum požadovaného zisku: (poradie, zisk) – rastúce zisky
    minima: VecDeque<(u64, f32)>,
    /// posledných `vyhlad` miním a ich súčet
    priemer: VecDeque<f32>,
    sucet: f64,
    poradie: u64,
    zisk: f32,
    najmensi_zisk: f32,
}

impl Obmedzovac {
    /// Obmedzovač so stropom `strop_dbtp` (napr. −1) pri frekvencii `fs`.
    pub fn novy(kanaly: usize, fs: f64, strop_dbtp: f64) -> Obmedzovac {
        let vyhlad = vyhlad(fs);
        let filter = crate::hlasitost::MeracSpicky::novy(1).filter();
        let sucty = filter.iter().map(|faza| faza.iter().map(|h| h.abs()).sum::<f32>());
        Obmedzovac {
            kanaly,
            strop: matematika::mocnina(10.0, (strop_dbtp - REZERVA_DB) / 20.0) as f32,
            vyhlad,
            uvolnenie: (1.0 - matematika::exp(-1.0 / (UVOLNENIE_MS / 1000.0 * fs))) as f32,
            // o tisícinu viac kvôli zaokrúhľovaniu
            najviac_filtra: sucty.fold(1.0, f32::max) * 1.001,
            filter,
            okolie: vec![0.0; TP_ODBOCIEK * kanaly],
            oneskorene: std::iter::repeat_n(0.0, (vyhlad - 1) * kanaly).collect(),
            minima: VecDeque::new(),
            priemer: std::iter::repeat_n(1.0, vyhlad).collect(),
            sucet: vyhlad as f64,
            poradie: 0,
            zisk: 1.0,
            najmensi_zisk: 1.0,
        }
    }

    /// Oneskorenie výstupu vo vzorkách (výhľad a stred filtra špičky).
    pub fn oneskorenie(&self) -> usize {
        // výhľad − 1 (zisk v čase špičky) + 5 (rámec v strede okolia je o 5 starší ako najnovší)
        self.vyhlad - 1 + (TP_ODBOCIEK - 1 - TP_ONESKORENIE)
    }

    /// [`Obmedzovac::oneskorenie`] pri frekvencii `fs`.
    pub fn oneskorenie_pri(fs: f64) -> usize {
        vyhlad(fs) - 1 + (TP_ODBOCIEK - 1 - TP_ONESKORENIE)
    }

    /// Najmenší zisk od začiatku (koľko obmedzovač najviac ubral, lineárne).
    pub fn najmensi_zisk(&self) -> f32 {
        self.najmensi_zisk
    }

    /// Spracuje prekladané vzorky; výstup (rovnako veľa, oneskorený o [`Obmedzovac::oneskorenie`]) pridá do `vystup`.
    pub fn spracuj(&mut self, vstup: &[f32], vystup: &mut Vec<f32>) {
        let k = self.kanaly;
        // v tichšom zvuku nemôže byť špička nad stropom ani medzi vzorkami: netreba ju počítať
        let najvyssia = self.okolie.iter().chain(vstup).fold(0.0f32, |a, x| a.max(x.abs()));
        let pod_stropom = najvyssia * self.najviac_filtra <= self.strop;
        for ramec in vstup.chunks_exact(k) {
            // 1. neplatné vzorky → 0; okolie pre odhad špičky
            self.okolie.drain(..k);
            self.okolie.extend(ramec.iter().map(|x| if x.is_finite() { *x } else { 0.0 }));
            // 2. odhad skutočnej špičky rámca v strede okolia (oneskorený o TP_ONESKORENIE)
            let mut tp = 0.0f32;
            for c in 0..if pod_stropom { 0 } else { k } {
                tp = tp.max(self.okolie[(TP_ONESKORENIE - 1) * k + c].abs());
                tp = tp.max(self.okolie[TP_ONESKORENIE * k + c].abs());
                for faza in &self.filter {
                    let mut s = 0.0f32;
                    for (j, h) in faza.iter().enumerate() {
                        s += self.okolie[j * k + c] * h;
                    }
                    tp = tp.max(s.abs());
                }
            }
            let pozadovany = if tp > self.strop { self.strop / tp } else { 1.0 };
            // 3. kĺzavé minimum cez výhľad (monotónny rad)
            while self.minima.back().is_some_and(|&(_, g)| g >= pozadovany) {
                self.minima.pop_back();
            }
            self.minima.push_back((self.poradie, pozadovany));
            while self.minima.front().is_some_and(|&(i, _)| i + (self.vyhlad as u64) <= self.poradie) {
                self.minima.pop_front();
            }
            self.poradie += 1;
            let minimum = self.minima.front().map_or(1.0, |&(_, g)| g);
            // 4. kĺzavý priemer miním (hladký nábeh); uvoľnenie len smerom nahor
            self.sucet += minimum as f64 - self.priemer.pop_front().unwrap_or(1.0) as f64;
            self.priemer.push_back(minimum);
            let hladky = ((self.sucet / self.vyhlad as f64) as f32).min(1.0);
            self.zisk = hladky.min(self.zisk + (1.0 - self.zisk) * self.uvolnenie);
            self.najmensi_zisk = self.najmensi_zisk.min(self.zisk);
            // 5. oneskorený rámec × zisk
            let x = &self.okolie[TP_ONESKORENIE * k..(TP_ONESKORENIE + 1) * k];
            self.oneskorene.extend(x.iter().copied());
            for _ in 0..k {
                vystup.push(self.oneskorene.pop_front().unwrap_or(0.0) * self.zisk);
            }
        }
    }

    /// Koniec prúdu: dodá oneskorené vzorky (doplní ticho).
    pub fn dokonci(&mut self, vystup: &mut Vec<f32>) {
        let ticho = vec![0.0f32; self.oneskorenie() * self.kanaly];
        self.spracuj(&ticho, vystup);
    }
}

/// Plynulý prechod: stlmenie → zmena → nábeh (obálka zvýšeného kosínusu).
#[derive(Clone, Debug)]
pub struct Prechod {
    dlzka: usize,
    /// poloha v obálke: 0 … dlzka = stlmenie, dlzka … 2·dlzka = nábeh; `None` = bez prechodu (zisk 1)
    poloha: Option<usize>,
    zmena_hotova: bool,
}

impl Prechod {
    pub fn novy(fs: f64) -> Prechod {
        Prechod {
            dlzka: ((PRECHOD_MS / 1000.0 * fs).round() as usize).max(1),
            poloha: None,
            zmena_hotova: false,
        }
    }

    /// Začne prechod (stlmenie); keď je zvuk ticho, [`Prechod::treba_zmenit`] vráti `true` raz.
    pub fn zacni(&mut self) {
        self.poloha = Some(0);
        self.zmena_hotova = false;
    }

    /// Zvuk je stlmený – teraz urobiť zmenu (vráti `true` raz za prechod).
    pub fn treba_zmenit(&mut self) -> bool {
        if self.poloha.is_some_and(|p| p >= self.dlzka) && !self.zmena_hotova {
            self.zmena_hotova = true;
            return true;
        }
        false
    }

    pub fn bezi(&self) -> bool {
        self.poloha.is_some()
    }

    /// Zisk pre ďalší rámec (a posun obálky). Stlmenie sa zastaví na nule, kým sa zmena neurobí.
    pub fn zisk(&mut self) -> f32 {
        let Some(p) = self.poloha else { return 1.0 };
        let d = self.dlzka;
        let g = if p < d {
            0.5 + 0.5 * matematika::cos(std::f64::consts::PI * p as f64 / d as f64)
        } else if p < 2 * d {
            0.5 - 0.5 * matematika::cos(std::f64::consts::PI * (p - d) as f64 / d as f64)
        } else {
            1.0
        };
        if p < d || self.zmena_hotova {
            self.poloha = if p + 1 >= 2 * d { None } else { Some(p + 1) };
        }
        g as f32
    }

    /// Prechod na prekladané vzorky na mieste.
    pub fn uprav(&mut self, vzorky: &mut [f32], kanaly: usize) {
        if !self.bezi() {
            return;
        }
        for ramec in vzorky.chunks_exact_mut(kanaly) {
            let g = self.zisk();
            ramec.iter_mut().for_each(|x| *x *= g);
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::hlasitost::{MeracSpicky, db};

    const FS: f64 = 48_000.0;

    /// Preskočený odhad špičky v tichšom zvuku nič nezmení, ani na rozhraní s hlasným.
    #[test]
    fn tichsi_zvuk_bez_odhadu_spicky() {
        let v: Vec<f32> =
            [0.3, 0.79, 1.4, 0.6, 0.2].iter().flat_map(|a| sinus(11_000.0, *a, 3_000, 0.7)).collect();
        let mut vysledky = [1.0, 1e9].map(|krat| {
            let mut o = Obmedzovac::novy(1, FS, -1.0);
            o.najviac_filtra *= krat;
            let mut von = Vec::new();
            v.chunks(700).for_each(|k| o.spracuj(k, &mut von));
            von
        });
        assert_eq!(std::mem::take(&mut vysledky[0]), vysledky[1]);
    }

    fn sinus(f: f64, a: f64, n: usize, faza: f64) -> Vec<f32> {
        (0..n)
            .map(|i| (a * matematika::sin(2.0 * std::f64::consts::PI * f * i as f64 / FS + faza)) as f32)
            .collect()
    }

    fn cele(o: &mut Obmedzovac, x: &[f32]) -> Vec<f32> {
        let mut v = Vec::new();
        o.spracuj(x, &mut v);
        v
    }

    #[test]
    fn tichsi_signal_prejde_bez_zmeny() {
        let x = sinus(1000.0, 0.5, 9600, 0.3);
        let mut o = Obmedzovac::novy(1, FS, -1.0);
        let d = o.oneskorenie();
        let y = cele(&mut o, &x);
        assert_eq!(y.len(), x.len());
        assert!(y[..d].iter().all(|v| *v == 0.0));
        assert_eq!(&y[d..], &x[..x.len() - d], "bitovo, len oneskorené");
        assert_eq!(o.najmensi_zisk(), 1.0);
    }

    #[test]
    fn hlasny_orezany_signal_pod_minus_1_dbtp() {
        // sínus 1 kHz +12 dB orezaný na ±1 (najhorší prípad z návrhu) a sínus 12 kHz s medzivzorkovou špičkou
        let orezany: Vec<f32> = sinus(1000.0, 4.0, 48_000, 0.0).iter().map(|v| v.clamp(-1.0, 1.0)).collect();
        let medzi = sinus(12_000.0, 1.3, 48_000, std::f64::consts::FRAC_PI_4);
        for (meno, x) in [("orezaný", orezany), ("12 kHz", medzi)] {
            let st: Vec<f32> = x.iter().flat_map(|v| [*v, *v * 0.9]).collect();
            let mut o = Obmedzovac::novy(2, FS, -1.0);
            let mut y = cele(&mut o, &st);
            o.dokonci(&mut y);
            let mut m = MeracSpicky::novy(2);
            m.pridaj(&y);
            let tp = db(m.najvacsia());
            assert!(tp <= -1.0, "{meno}: skutočná špička {tp:.2} dBTP");
            assert!(tp >= -2.0, "{meno}: obmedzovač neuberá priveľa ({tp:.2} dBTP)");
        }
    }

    #[test]
    fn neplatne_vzorky_a_uvolnenie() {
        let mut x = sinus(440.0, 0.3, 96_000, 0.0);
        x[1000] = f32::NAN;
        x[1001] = f32::INFINITY;
        // krátky hlasný úder, potom zas tichšie – zisk sa vráti na 1
        for v in &mut x[10_000..10_480] {
            *v *= 5.0;
        }
        let mut o = Obmedzovac::novy(1, FS, -1.0);
        let y = cele(&mut o, &x);
        assert!(y.iter().all(|v| v.is_finite()));
        assert!(o.najmensi_zisk() < 0.7);
        let d = o.oneskorenie();
        // 1 s po údere (10 časových konštánt uvoľnenia): zisk späť pri 1 (rozdiel voči vstupu < 0,1 %)
        let od = 10_480 + 48_000;
        assert!(
            y[od + d..od + d + 1000].iter().zip(&x[od..od + 1000]).all(|(a, b)| (a - b).abs() <= 0.001 * 0.3)
        );
    }

    #[test]
    fn prechod_bez_skoku() {
        let mut p = Prechod::novy(FS);
        let mut x = vec![0.5f32; 4 * 1440];
        p.zacni();
        let (prva, druha) = x.split_at_mut(1440);
        p.uprav(prva, 1);
        assert!(p.treba_zmenit() && !p.treba_zmenit(), "zmena raz");
        p.uprav(druha, 1);
        assert!(!p.bezi());
        // žiadny skok: najväčší rozdiel susedných vzoriek ≤ π/2 · a / dĺžka (zvýšený kosínus)
        let najviac = std::f32::consts::FRAC_PI_2 * 0.5 / 1440.0 * 1.01;
        assert!(x.windows(2).all(|w| (w[1] - w[0]).abs() <= najviac));
        assert_eq!((x[0], x[1440 - 1].abs() < 1e-4, x[4 * 1440 - 1]), (0.5, true, 0.5));
        // bez zmeny ostane stlmené
        let mut p = Prechod::novy(FS);
        p.zacni();
        let mut y = vec![1.0f32; 4000];
        p.uprav(&mut y, 1);
        assert!(y[1440..].iter().all(|v| *v == 0.0), "čaká na zmenu v tichu");
    }
}

/// Výpis nameraných hodnôt (`cargo test -p lyra-ladenie --release -- --ignored --nocapture`).
#[cfg(test)]
#[test]
#[ignore]
fn vypis_obmedzovaca() {
    use crate::hlasitost::{MeracSpicky, db};
    let fs = 48_000.0;
    let s = |f: f64, a: f64, faza: f64| -> Vec<f32> {
        (0..48_000)
            .map(|i| (a * matematika::sin(2.0 * std::f64::consts::PI * f * i as f64 / fs + faza)) as f32)
            .collect()
    };
    let orezany: Vec<f32> = s(1000.0, 4.0, 0.0).iter().map(|v| v.clamp(-1.0, 1.0)).collect();
    for (meno, x) in
        [("orezaný +12 dB", orezany), ("12 kHz medzivzorková", s(12_000.0, 1.3, std::f64::consts::FRAC_PI_4))]
    {
        let mut pred = MeracSpicky::novy(1);
        pred.pridaj(&x);
        let mut o = Obmedzovac::novy(1, fs, -1.0);
        let mut y = Vec::new();
        o.spracuj(&x, &mut y);
        o.dokonci(&mut y);
        let mut po = MeracSpicky::novy(1);
        po.pridaj(&y);
        println!(
            "obmedzovač {meno}: pred {:.2} dBTP, po {:.2} dBTP, najmenší zisk {:.2} dB",
            db(pred.najvacsia()),
            db(po.najvacsia()),
            db(o.najmensi_zisk())
        );
    }
}
