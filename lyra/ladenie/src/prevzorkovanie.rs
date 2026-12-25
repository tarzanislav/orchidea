//! **Prevzorkovač ľubovoľného pomeru** (krok L1 z H433, časť 2.5): polyfázový filter FIR – sinc × okno Kaiser
//! (Kaiser 1974; Crochiere a Rabiner, Multirate Digital Signal Processing, 1983; tabuľka fáz s lineárnou
//! interpoláciou ako J. O. Smith, „Digital Audio Resampling“), **128 fáz × 64 odbočiek**, β = 12,3 (útlm ≈ 120 dB),
//! medza 23 kHz pri 48 kHz (0,958 Nyquistovej frekvencie vstupu; pri zmenšovaní frekvencie ešte × 1/krok).
//!
//! - **Krok** = koľko vstupných vzoriek pripadá na jednu výstupnú. Preladenie 440 → 432 Hz: krok 54/55 – z 54
//!   vzoriek vznikne 55, tón × 54/55, dĺžka × 55/54 („pomalšia páska“, verné preladenie súborov).
//! - **Nulová fáza:** výstupná vzorka m leží presne v čase m · krok vstupu (filter je súmerný); prvých 31 vzoriek
//!   histórie sú nuly, výstup za vstupom zaostáva o 32 vzoriek (0,7 ms pri 48 kHz), [`Prevzorkovac::dokonci`]
//!   dodá zvyšok. Z N vstupných vzoriek vznikne presne ⌈N / krok⌉ výstupných.
//! - **Zmena kroku za behu** ([`Prevzorkovac::nastav_krok`] – presné ladenie podľa merania, najviac pár percent):
//!   tabuľka sa nemení, výstup je plynulý.
//! - **Krok 1** = výstup je vstup bez zmeny (filter sa obíde).
//! - Kanály sú prekladané (ľ, p, ľ, p …); všetky dostanú tie isté koeficienty.

use orchidea_jadro::matematika;

/// Počet fáz tabuľky (medzi nimi lineárna interpolácia).
pub const FAZ: usize = 128;
/// Počet odbočiek filtra (vstupných vzoriek na jednu výstupnú).
pub const ODBOCIEK: usize = 64;
const POL: usize = ODBOCIEK / 2;
/// Parameter okna Kaiser (útlm ≈ 120 dB – Kaiser: β = 0,1102 · (A − 8,7)).
pub const BETA: f64 = 12.3;
/// Medza filtra ako podiel Nyquistovej frekvencie vstupu (23 kHz pri 48 kHz).
pub const MEDZA: f64 = 23.0 / 24.0;

/// Modifikovaná Besselova funkcia prvého druhu, rádu 0 (rad Σ ((x/2)^k / k!)²).
fn bessel_i0(x: f64) -> f64 {
    let (mut suma, mut clen) = (1.0, 1.0);
    for k in 1..60 {
        clen *= (x / 2.0) / k as f64;
        suma += clen * clen;
        if clen * clen < suma * 1e-17 {
            break;
        }
    }
    suma
}

/// Jadro filtra h(τ) = fc · sinc(fc · τ) · w(τ / POL), τ vo vstupných vzorkách.
fn jadro(tau: f64, fc: f64) -> f64 {
    let t = tau / POL as f64;
    if t.abs() >= 1.0 {
        return 0.0;
    }
    let x = std::f64::consts::PI * fc * tau;
    let sinc = if x.abs() < 1e-12 { 1.0 } else { matematika::sin(x) / x };
    fc * sinc * bessel_i0(BETA * matematika::odmocnina(1.0 - t * t)) / bessel_i0(BETA)
}

/// Prevzorkovač prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct Prevzorkovac {
    kanaly: usize,
    krok: f64,
    /// (FAZ + 1) × ODBOCIEK; riadok p = jadro v čase p/FAZ + 31 − j, súčet riadku 1
    tabulka: Vec<f32>,
    /// vstupné rámce, ktoré ešte treba (prekladané); rámec f vstupu je na indexe f + 31 − `zahodene`
    historia: Vec<f32>,
    /// koľko rámcov sa už z histórie zahodilo
    zahodene: u64,
    /// čas výstupnej vzorky m vo vstupných rámcoch = `t0 + (m − m0) · krok` (bez sčítavania chýb – výsledok
    /// nezávisí od toho, po akých kusoch vstup prichádza)
    t0: f64,
    m0: u64,
    /// poradie ďalšej výstupnej vzorky
    m: u64,
    koeficienty: [f32; ODBOCIEK],
}

impl Prevzorkovac {
    /// Prevzorkovač pre `kanaly` kanálov s krokom `krok` (vstupných vzoriek na výstupnú, 0,25–4).
    pub fn novy(kanaly: usize, krok: f64) -> Prevzorkovac {
        assert!(kanaly >= 1 && (0.25..=4.0).contains(&krok), "kanály a krok prevzorkovača");
        let fc = MEDZA * (1.0 / krok).min(1.0);
        let mut tabulka = vec![0.0f32; (FAZ + 1) * ODBOCIEK];
        for p in 0..=FAZ {
            let riadok: Vec<f64> = (0..ODBOCIEK)
                .map(|j| jadro(p as f64 / FAZ as f64 + (POL - 1) as f64 - j as f64, fc))
                .collect();
            let suma: f64 = riadok.iter().sum();
            for (j, h) in riadok.iter().enumerate() {
                tabulka[p * ODBOCIEK + j] = (h / suma) as f32;
            }
        }
        Prevzorkovac {
            kanaly,
            krok,
            tabulka,
            historia: vec![0.0; (POL - 1) * kanaly],
            zahodene: 0,
            t0: 0.0,
            m0: 0,
            m: 0,
            koeficienty: [0.0; ODBOCIEK],
        }
    }

    pub fn krok(&self) -> f64 {
        self.krok
    }

    /// Nový krok za behu (tabuľka filtra ostáva – zmena najviac pár percent).
    pub fn nastav_krok(&mut self, krok: f64) {
        assert!((0.25..=4.0).contains(&krok), "krok prevzorkovača");
        self.t0 = self.cas(self.m);
        self.m0 = self.m;
        self.krok = krok;
    }

    fn cas(&self, m: u64) -> f64 {
        self.t0 + (m - self.m0) as f64 * self.krok
    }

    /// Ešte nič nespracované a krok 1 – filter sa obíde.
    fn obist(&self) -> bool {
        self.krok == 1.0
            && self.m == 0
            && self.zahodene == 0
            && self.historia.len() == (POL - 1) * self.kanaly
    }

    /// Spracuje prekladané vzorky `vstup` (počet deliteľný počtom kanálov) a výstup pridá do `vystup`.
    pub fn spracuj(&mut self, vstup: &[f32], vystup: &mut Vec<f32>) {
        debug_assert_eq!(vstup.len() % self.kanaly, 0);
        if self.obist() {
            vystup.extend_from_slice(vstup);
            return;
        }
        self.historia.extend_from_slice(vstup);
        let k = self.kanaly;
        let ramcov = (self.historia.len() / k) as u64;
        loop {
            let t = self.cas(self.m);
            let n = t.floor();
            // index rámca floor(t) v histórii; treba rámce od n − 31 po n + 32
            let i = n as i64 + (POL as i64 - 1) - self.zahodene as i64;
            debug_assert!(i >= POL as i64 - 1, "história drží 31 rámcov pred časom");
            if i + POL as i64 >= ramcov as i64 {
                break;
            }
            let mu = t - n;
            let pf = mu * FAZ as f64;
            let p = (pf.floor() as usize).min(FAZ - 1);
            let a = (pf - p as f64) as f32;
            let (r0, r1) =
                (&self.tabulka[p * ODBOCIEK..][..ODBOCIEK], &self.tabulka[(p + 1) * ODBOCIEK..][..ODBOCIEK]);
            for j in 0..ODBOCIEK {
                self.koeficienty[j] = r0[j] + (r1[j] - r0[j]) * a;
            }
            let zaciatok = (i as usize + 1 - POL) * k;
            for c in 0..k {
                let mut s = 0.0f32;
                for (j, h) in self.koeficienty.iter().enumerate() {
                    s += self.historia[zaciatok + j * k + c] * h;
                }
                vystup.push(s);
            }
            self.m += 1;
        }
        // spotrebované rámce preč (31 pred ďalším časom ostáva)
        let dalsi = self.cas(self.m).floor() as i64;
        let zahod = (dalsi - self.zahodene as i64).clamp(0, ramcov as i64) as u64;
        if zahod > 0 {
            self.historia.drain(..zahod as usize * k);
            self.zahodene += zahod;
        }
    }

    /// Koniec prúdu: dodá výstup za posledné vstupné vzorky (história sa doplní nulami).
    pub fn dokonci(&mut self, vystup: &mut Vec<f32>) {
        if self.obist() {
            return;
        }
        let nuly = vec![0.0f32; POL * self.kanaly];
        self.spracuj(&nuly, vystup);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    fn sinus(f: f64, n: usize, a: f64) -> Vec<f32> {
        (0..n).map(|i| (a * matematika::sin(2.0 * std::f64::consts::PI * f * i as f64 / FS)) as f32).collect()
    }

    /// Zvyšok (skreslenie + šum) proti ideálu v dB: výstup m má byť a · sin(2π f (m · krok) / fs).
    fn zvysok_db(vystup: &[f32], f: f64, a: f64, krok: f64, okraj: usize) -> f64 {
        let (mut chyba, mut signal) = (0.0f64, 0.0f64);
        for (m, v) in vystup.iter().enumerate().skip(okraj).take(vystup.len() - 2 * okraj) {
            let ideal = a * matematika::sin(2.0 * std::f64::consts::PI * f * m as f64 * krok / FS);
            chyba += (*v as f64 - ideal).powi(2);
            signal += ideal * ideal;
        }
        10.0 * (chyba / signal).log10()
    }

    fn cele(p: &mut Prevzorkovac, vstup: &[f32]) -> Vec<f32> {
        let mut v = Vec::new();
        p.spracuj(vstup, &mut v);
        p.dokonci(&mut v);
        v
    }

    #[test]
    fn dlzka_presne_55_z_54() {
        for n in [54usize * 1000, 54 * 1000 + 7, 1] {
            let mut p = Prevzorkovac::novy(1, crate::POMER_432);
            let v = cele(&mut p, &vec![0.1; n]);
            assert_eq!(v.len(), ((n as f64) / crate::POMER_432 - 1e-9).ceil() as usize, "N {n}");
        }
    }

    #[test]
    fn sinus_440_na_432_a_zvysok() {
        let krok = crate::POMER_432;
        // 440 Hz → 432,000 Hz: zvyšok proti ideálnemu 432 Hz (frekvenčná chyba by zvyšok zväčšila)
        let mut p = Prevzorkovac::novy(1, krok);
        let v = cele(&mut p, &sinus(440.0, 48_000, 0.5));
        let z = zvysok_db(&v, 440.0, 0.5, krok, 200);
        assert!(z <= -90.0, "440 → 432 Hz: zvyšok {z:.1} dB");
        // 1 kHz a 10 kHz
        for f in [1000.0, 10_000.0] {
            let mut p = Prevzorkovac::novy(1, krok);
            let v = cele(&mut p, &sinus(f, 24_000, 0.5));
            let z = zvysok_db(&v, f, 0.5, krok, 200);
            assert!(z <= -90.0, "{f} Hz: zvyšok {z:.1} dB");
        }
        // 15 kHz a 19 kHz – bližšie k medzi rastie zvlnenie prechodu filtra (namerané 25. 12.: −93,3 a −89,2 dB)
        for (f, prah) in [(15_000.0, -90.0), (19_000.0, -85.0)] {
            let mut p = Prevzorkovac::novy(1, krok);
            let v = cele(&mut p, &sinus(f, 24_000, 0.5));
            let z = zvysok_db(&v, f, 0.5, krok, 200);
            assert!(z <= prah, "{f} Hz: zvyšok {z:.1} dB");
        }
    }

    /// Výpis nameraných hodnôt do denníka práce (`cargo test -p lyra-ladenie -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn vypis_merani() {
        let krok = crate::POMER_432;
        for f in [440.0, 1000.0, 5000.0, 10_000.0, 15_000.0, 19_000.0, 20_000.0] {
            let mut p = Prevzorkovac::novy(1, krok);
            let v = cele(&mut p, &sinus(f, 48_000, 0.5));
            println!("{f} Hz → {:.3} Hz: zvyšok {:.1} dB", f * krok, zvysok_db(&v, f, 0.5, krok, 200));
        }
    }

    #[test]
    fn krok_1_vystup_je_vstup() {
        let x = sinus(1234.5, 1000, 0.3);
        let mut p = Prevzorkovac::novy(2, 1.0);
        let st: Vec<f32> = x.iter().flat_map(|v| [*v, -*v]).collect();
        assert_eq!(cele(&mut p, &st), st);
    }

    #[test]
    fn po_kusoch_rovnako_ako_naraz_a_stereo() {
        let l = sinus(440.0, 9000, 0.4);
        let r = sinus(660.0, 9000, 0.2);
        let st: Vec<f32> = l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).collect();
        let naraz = cele(&mut Prevzorkovac::novy(2, crate::POMER_432), &st);
        let mut p = Prevzorkovac::novy(2, crate::POMER_432);
        let mut po_kusoch = Vec::new();
        let mut i = 0;
        for (k, dlzka) in [1usize, 7, 128, 1000, 3, 4096].iter().cycle().enumerate() {
            if i >= 9000 || k > 100 {
                break;
            }
            let d = (*dlzka).min(9000 - i);
            p.spracuj(&st[2 * i..2 * (i + d)], &mut po_kusoch);
            i += d;
        }
        p.dokonci(&mut po_kusoch);
        assert_eq!(naraz, po_kusoch, "bitovo rovnako po kusoch aj naraz");
        // kanály sa nemiešajú: ľavý = mono prevzorkovanie ľavého
        let mono = cele(&mut Prevzorkovac::novy(1, crate::POMER_432), &l);
        let lavy: Vec<f32> = naraz.iter().step_by(2).copied().collect();
        assert_eq!(lavy, mono);
    }

    #[test]
    fn zmena_kroku_plynulo() {
        let mut p = Prevzorkovac::novy(1, crate::POMER_432);
        let x = sinus(440.0, 48_000, 0.5);
        let mut v = Vec::new();
        p.spracuj(&x[..24_000], &mut v);
        p.nastav_krok(432.0 / 442.0);
        p.spracuj(&x[24_000..], &mut v);
        // žiadny skok: rozdiel susedných vzoriek nikde väčší ako pri čistom sínuse (2π f / fs · a)
        let najviac = 2.0 * std::f32::consts::PI * 440.0 / 48_000.0 * 0.5 * 1.05;
        assert!(v.windows(2).skip(100).all(|w| (w[1] - w[0]).abs() <= najviac));
    }

    #[test]
    fn dc_a_bessel() {
        // stála hodnota prejde presne (súčet riadku tabuľky je 1)
        let mut p = Prevzorkovac::novy(1, 0.9817);
        let v = cele(&mut p, &vec![0.25; 4000]);
        assert!(v[100..3900].iter().all(|x| (x - 0.25).abs() < 1e-6));
        assert!(
            (bessel_i0(0.0) - 1.0).abs() < 1e-15 && (bessel_i0(1.0) - 1.266_065_877_752_008_4).abs() < 1e-12
        );
    }
}
