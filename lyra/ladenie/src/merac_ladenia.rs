//! **Merač ladenia** (krok L5 z H433, časť 4.1): v akom ladení nahrávka je („Ladenie: 442,4 Hz → 432,0 Hz“).
//!
//! - **Vrcholy spektra** (STFT Hann 4096, krok 1024, zmes kanálov) a ich **okamžité frekvencie** z prírastku
//!   fázy medzi rámcami; len **ustálené** vrcholy (nie nové – úder, nástup tónu) v pásme **100–1000 Hz**
//!   a nad −50 dB pod najsilnejším vrcholom rámca.
//! - Odchýlka každého vrcholu od mriežky poltónov okolo 440 Hz v centoch (−50 až +50) a dva odhady:
//!   **kruhový priemer** (odchýlka ako uhol, 100 centov = celá otáčka; dĺžka priemerného vektora = spoľahlivosť R;
//!   Dressler a Streich, ISMIR 2007) a **maximum vyhladeného histogramu** po 0,5 centu (Gómez; Harte a Sandler).
//!   Váha vrcholu = jeho amplitúda.
//! - **Zobrazenie** (pravidlo z návrhu): histogram, keď sa s kruhovým priemerom zhodnú do 3 centov; inak kruhový
//!   priemer so znakom „≈“, keď R ≥ 0,3; inak „neurčené“ (bicie, hudba mimo rovnomerne temperovaného ladenia).
//! - **Pamäť na skladbu**: [`MeracLadenia::nova_skladba`] (nový názov z ICY, nový súbor) začne meranie znova.
//! - **Hranice** (fakt z návrhu): ladenie líšiace sa o celý poltón (415 vs. 440 Hz) merač nerozlíši – mriežka je
//!   tá istá.

use crate::fft::{Komplex, RealnaFft};
use crate::vokoder::atan2;
use orchidea_jadro::matematika;

const N: usize = 4096;
const HOP: usize = 1024;
const DVE_PI: f64 = 2.0 * std::f64::consts::PI;
/// Pásmo vrcholov (Hz).
pub const PASMO: (f64, f64) = (100.0, 1000.0);
/// Histogram: 200 košov po 0,5 centu (−50 … +50).
const KOSOV: usize = 200;
/// Zhoda odhadov pre presný údaj (centy).
pub const ZHODA_CENTOV: f64 = 3.0;
/// Najmenšia spoľahlivosť pre približný údaj.
pub const NAJMENSIA_SPOLAHLIVOST: f64 = 0.3;
/// Najmenej vrcholov pred prvým údajom.
const NAJMENEJ_VRCHOLOV: f64 = 50.0;

/// Ako istý je údaj.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Istota {
    /// oba odhady sa zhodujú
    Presne,
    /// len kruhový priemer („≈“)
    Priblizne,
    /// bicie, hovorené slovo, hudba mimo mriežky – číslo sa neukáže
    Neurcene,
}

/// Výsledok merania.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladenie {
    /// odhad ladenia A (Hz) – pri [`Istota::Neurcene`] bez významu
    pub a_hz: f64,
    /// spoľahlivosť R kruhového priemeru (0–1)
    pub spolahlivost: f64,
    pub istota: Istota,
}

impl Ladenie {
    /// Pomer na preladenie na `ciel_hz` (napr. 432): cieľ / zmerané; pri neurčenom alebo už naladenom (±6 centov)
    /// `None` – platí pevný posun alebo nič.
    pub fn pomer_na(&self, ciel_hz: f64) -> Option<f64> {
        if self.istota == Istota::Neurcene {
            return None;
        }
        let centy = 1200.0 * matematika::log2(ciel_hz / self.a_hz);
        (centy.abs() > 6.0).then_some(ciel_hz / self.a_hz)
    }
}

/// Odchýlka frekvencie `f` od mriežky poltónov okolo 440 Hz v centoch (−50 … +50).
pub fn odchylka_centov(f: f64) -> f64 {
    let c = 1200.0 * matematika::log2(f / 440.0);
    c - 100.0 * (c / 100.0).round()
}

/// Merač ladenia prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct MeracLadenia {
    kanaly: usize,
    fs: f64,
    fft: RealnaFft,
    okno: Vec<f32>,
    ramec: Vec<f32>,
    spektrum: Vec<Komplex>,
    predosle: Vec<Komplex>,
    a: Vec<f32>,
    a_predosle: Vec<f32>,
    vstup: Vec<f32>,
    prvy: bool,
    // kruhový priemer a histogram (pamäť na skladbu)
    sum_cos: f64,
    sum_sin: f64,
    sum_vah: f64,
    histogram: Vec<f64>,
    vrcholov: f64,
}

impl MeracLadenia {
    pub fn novy(kanaly: usize, fs: f64) -> MeracLadenia {
        let h = N / 2 + 1;
        MeracLadenia {
            kanaly,
            fs,
            fft: RealnaFft::nova(N).expect("N je mocnina 2"),
            okno: (0..N)
                .map(|n| (0.5 - 0.5 * matematika::cos(DVE_PI * n as f64 / N as f64)) as f32)
                .collect(),
            ramec: vec![0.0; N],
            spektrum: vec![Komplex::NULA; h],
            predosle: vec![Komplex::NULA; h],
            a: vec![0.0; h],
            a_predosle: vec![0.0; h],
            vstup: Vec::new(),
            prvy: true,
            sum_cos: 0.0,
            sum_sin: 0.0,
            sum_vah: 0.0,
            histogram: vec![0.0; KOSOV],
            vrcholov: 0.0,
        }
    }

    /// Nová skladba – meranie od začiatku.
    pub fn nova_skladba(&mut self) {
        let (k, fs) = (self.kanaly, self.fs);
        *self = MeracLadenia::novy(k, fs);
    }

    /// Pridá prekladané vzorky.
    pub fn pridaj(&mut self, vstup: &[f32]) {
        let k = self.kanaly;
        for ramec in vstup.chunks_exact(k) {
            self.vstup.push(ramec.iter().sum::<f32>() / k as f32);
        }
        while self.vstup.len() >= N {
            self.rozober_ramec();
            self.vstup.drain(..HOP);
        }
    }

    fn rozober_ramec(&mut self) {
        for n in 0..N {
            self.ramec[n] = self.vstup[n] * self.okno[n];
        }
        std::mem::swap(&mut self.spektrum, &mut self.predosle);
        std::mem::swap(&mut self.a, &mut self.a_predosle);
        self.fft.dopredna(&self.ramec, &mut self.spektrum);
        for (a, z) in self.a.iter_mut().zip(&self.spektrum) {
            *a = z.vykon().sqrt();
        }
        if std::mem::replace(&mut self.prvy, false) {
            return;
        }
        let h = N / 2 + 1;
        let od = ((PASMO.0 * N as f64 / self.fs).floor() as usize).max(2);
        let po = ((PASMO.1 * N as f64 / self.fs).ceil() as usize).min(h - 3);
        let najsilnejsi = self.a[od..=po].iter().fold(0.0f32, |m, v| m.max(*v));
        if najsilnejsi <= 1e-6 {
            return;
        }
        let prah = najsilnejsi * 10f32.powf(-50.0 / 20.0);
        for i in od..=po {
            let a = self.a[i];
            let vrchol = a > prah
                && a > self.a[i - 1]
                && a > self.a[i - 2]
                && a >= self.a[i + 1]
                && a >= self.a[i + 2];
            // ustálený: nie o 6 dB silnejší než predošlý rámec
            if !vrchol || a > 2.0 * self.a_predosle[i].max(self.a_predosle[i - 1]).max(self.a_predosle[i + 1])
            {
                continue;
            }
            let z = self.spektrum[i].nasob(self.predosle[i].zdruzeny());
            let dphi = atan2(z.im as f64, z.re as f64);
            let omega = DVE_PI * i as f64 / N as f64;
            let w = omega
                + (dphi - omega * HOP as f64 - DVE_PI * ((dphi - omega * HOP as f64) / DVE_PI).round())
                    / HOP as f64;
            let f = w * self.fs / DVE_PI;
            if !(PASMO.0..=PASMO.1).contains(&f) {
                continue;
            }
            let d = odchylka_centov(f);
            let vaha = a as f64;
            let uhol = DVE_PI * d / 100.0;
            self.sum_cos += vaha * matematika::cos(uhol);
            self.sum_sin += vaha * matematika::sin(uhol);
            self.sum_vah += vaha;
            let kos = (((d + 50.0) / 100.0 * KOSOV as f64).floor() as usize).min(KOSOV - 1);
            self.histogram[kos] += vaha;
            self.vrcholov += 1.0;
        }
    }

    /// Terajší odhad; `None`, kým nie je dosť vrcholov.
    pub fn ladenie(&self) -> Option<Ladenie> {
        if self.vrcholov < NAJMENEJ_VRCHOLOV || self.sum_vah <= 0.0 {
            return None;
        }
        let r = (self.sum_cos * self.sum_cos + self.sum_sin * self.sum_sin).sqrt() / self.sum_vah;
        let kruh = atan2(self.sum_sin, self.sum_cos) * 100.0 / DVE_PI;
        // histogram vyhladený kruhovo (±3 koše, trojuholník) – maximum a jemné doladenie parabolou
        let hladky: Vec<f64> = (0..KOSOV)
            .map(|i| {
                (-3i64..=3)
                    .map(|d| {
                        self.histogram[(i as i64 + d).rem_euclid(KOSOV as i64) as usize]
                            * (4 - d.abs()) as f64
                    })
                    .sum()
            })
            .collect();
        let naj = (0..KOSOV).max_by(|a, b| hladky[*a].total_cmp(&hladky[*b])).unwrap_or(0);
        let (l, s, p) = (hladky[(naj + KOSOV - 1) % KOSOV], hladky[naj], hladky[(naj + 1) % KOSOV]);
        let jemne = if l - 2.0 * s + p != 0.0 { 0.5 * (l - p) / (l - 2.0 * s + p) } else { 0.0 };
        let hist = (naj as f64 + 0.5 + jemne) * 100.0 / KOSOV as f64 - 50.0;
        let rozdiel = {
            let d = hist - kruh;
            d - 100.0 * (d / 100.0).round()
        };
        let (centy, istota) = if rozdiel.abs() <= ZHODA_CENTOV && r >= NAJMENSIA_SPOLAHLIVOST {
            (hist, Istota::Presne)
        } else if r >= NAJMENSIA_SPOLAHLIVOST {
            (kruh, Istota::Priblizne)
        } else {
            (kruh, Istota::Neurcene)
        };
        Some(Ladenie { a_hz: 440.0 * matematika::mocnina(2.0, centy / 1200.0), spolahlivost: r, istota })
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    /// Umelá hudba: akordy a melódia (12 harmonických, mierna neharmonickosť strún), ladenie A = `a_hz`.
    fn hudba(a_hz: f64, sekund: f64, neharmonickost: f64) -> Vec<f32> {
        let n = (sekund * FS) as usize;
        let mut x = vec![0.0f64; n];
        // akordy po 1 s: C dur, F dur, G dur, A mol (MIDI), melódia po 0,25 s
        let akordy: [[i32; 3]; 4] = [[48, 52, 55], [53, 57, 60], [55, 59, 62], [57, 60, 64]];
        let melodia = [72, 74, 76, 77, 79, 77, 76, 74];
        let ton = |midi: i32| a_hz * matematika::mocnina(2.0, (midi - 69) as f64 / 12.0);
        let mut pridaj = |f0: f64, od: usize, dlzka: usize, hlasitost: f64| {
            for h in 1..=12 {
                let fh = f0 * h as f64 * (1.0 + neharmonickost * (h * h) as f64).sqrt();
                if fh > 20_000.0 {
                    break;
                }
                let a = hlasitost / h as f64;
                for (t, v) in x[od..(od + dlzka).min(n)].iter_mut().enumerate() {
                    let i = (od + t) as f64;
                    let obalka = (t as f64 / 480.0).min(1.0) * matematika::exp(-(t as f64) / (2.0 * FS));
                    *v += a * obalka * matematika::sin(DVE_PI * fh * i / FS + h as f64);
                }
            }
        };
        for s in 0..sekund as usize {
            for m in akordy[s % 4] {
                pridaj(ton(m), s * 48_000, 48_000, 0.08);
            }
        }
        for j in 0..(sekund * 4.0) as usize {
            pridaj(ton(melodia[j % 8]), j * 12_000, 12_000, 0.06);
        }
        x.iter().map(|v| *v as f32).collect()
    }

    fn zmeraj(x: &[f32]) -> Option<Ladenie> {
        let mut m = MeracLadenia::novy(1, FS);
        m.pridaj(x);
        m.ladenie()
    }

    #[test]
    fn odchylka_od_mriezky() {
        assert!(odchylka_centov(440.0).abs() < 1e-9);
        assert!((odchylka_centov(432.0) - (1200.0 * (432.0f64 / 440.0).log2() + 0.0)).abs() < 1e-9);
        assert!((odchylka_centov(880.0 * 2f64.powf(10.0 / 1200.0)) - 10.0).abs() < 1e-9);
        assert!((odchylka_centov(440.0 * 2f64.powf(49.0 / 1200.0)) - 49.0).abs() < 1e-9);
    }

    #[test]
    fn ladenia_432_az_445_do_3_centov_za_3_s() {
        for a in [432.0, 436.0, 440.0, 442.4, 445.0] {
            let l = zmeraj(&hudba(a, 3.0, 1e-4)).expect("údaj do 3 s");
            let chyba = 1200.0 * (l.a_hz / a).log2();
            assert!(
                chyba.abs() <= 3.0,
                "A = {a}: zmerané {:.2} Hz ({chyba:+.2} centu, R {:.2})",
                l.a_hz,
                l.spolahlivost
            );
            assert_eq!(l.istota, Istota::Presne, "A = {a}");
        }
    }

    #[test]
    fn bicie_a_tony_mimo_mriezky_su_neurcene() {
        // šum s krátkymi údermi
        let mut s = 7u64;
        let bicie: Vec<f32> = (0..3 * 48_000)
            .map(|i| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                let r = ((s >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0;
                r * (-((i % 12_000) as f32) / 600.0).exp() * 0.5
            })
            .collect();
        assert!(zmeraj(&bicie).is_none_or(|l| l.istota == Istota::Neurcene));
        // tóny rovnomerne rozložené mimo mriežky: 10 tónov s krokom 310 centov → odchýlky po 10 centov cez celých 100
        // (tóny aspoň 3 kanály FFT od seba, aby boli samostatné vrcholy)
        let n = 3 * 48_000;
        let tony: Vec<f32> = (0..n)
            .map(|i| {
                (0..10)
                    .map(|j| {
                        let f = 190.0 * 2f64.powf(j as f64 * 310.0 / 1200.0);
                        0.04 * (DVE_PI * f * i as f64 / FS).sin()
                    })
                    .sum::<f64>() as f32
            })
            .collect();
        let l = zmeraj(&tony).unwrap();
        assert_eq!(l.istota, Istota::Neurcene, "R {:.2}", l.spolahlivost);
    }

    /// Výpis nameraných hodnôt (`cargo test -p lyra-ladenie --release -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn vypis_meraca_ladenia() {
        for s in [3.0, 10.0] {
            for a in [432.0, 436.0, 440.0, 442.4, 445.0] {
                let l = zmeraj(&hudba(a, s, 1e-4)).unwrap();
                println!(
                    "merač ladenia {s} s, A = {a}: {:.2} Hz ({:+.2} centu), R {:.2}, {:?}",
                    l.a_hz,
                    1200.0 * (l.a_hz / a).log2(),
                    l.spolahlivost,
                    l.istota
                );
            }
        }
    }

    #[test]
    fn pomer_na_432_a_nova_skladba() {
        let l = zmeraj(&hudba(442.4, 3.0, 1e-4)).unwrap();
        let p = l.pomer_na(432.0).unwrap();
        assert!((p - 432.0 / 442.4).abs() < 432.0 / 442.4 * 0.002, "pomer {p}");
        // už v 432 Hz → nič
        let l = zmeraj(&hudba(432.0, 3.0, 1e-4)).unwrap();
        assert_eq!(l.pomer_na(432.0), None);
        let mut m = MeracLadenia::novy(1, FS);
        m.pridaj(&hudba(440.0, 3.0, 1e-4));
        assert!(m.ladenie().is_some());
        m.nova_skladba();
        assert!(m.ladenie().is_none());
    }
}
