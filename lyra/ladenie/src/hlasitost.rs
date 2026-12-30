//! **Hlasitosť a skutočná špička** (krok L4 z H433, časť 4.2; spoločné s krokom R5 z H430) podľa
//! **ITU-R BS.1770-5 (11/2023)** a **EBU Tech 3341 v4**: váhový filter K, okamžitá hlasitosť M (0,4 s),
//! krátkodobá S (3 s), integrovaná I s bránami (absolútna −70 LUFS, relatívna −10 LU) a skutočná špička
//! (4-násobné prevzorkovanie, príloha 2 normy).
//!
//! - **Filter K**: dva bikvadratické filtre – predfilter (výšková polica +4 dB) a „RLB“ (horná priepusť ~38 Hz).
//!   Norma dáva koeficienty pre 48 kHz ([`KOEF_48K`]); pre iné frekvencie sa odvodia bilineárnou transformáciou
//!   z parametrov analógového vzoru (f₀, Q, zisk), ktoré koeficienty pri 48 kHz reprodukujú (skúška nižšie).
//! - **Integrovaná hlasitosť** z histogramu blokov po 0,01 LU (EBU Tech 3341, časť o pamäti – pamäť nerastie
//!   s dĺžkou programu); bloky 400 ms s krokom 100 ms (75 % prekrytie).
//! - **Skutočná špička**: vlastný polyfázový filter 4 fázy × 12 odbočiek (sinc × Kaiser); norma uvádza filter
//!   len ako príklad.
//! - Váhy kanálov: ľavý, pravý, stredný 1,0; zadné 1,41 (pre stereo obe 1,0).

use orchidea_jadro::matematika;

/// Normatívne koeficienty filtra K pri 48 kHz (BS.1770, tabuľky 1 a 2): (b0, b1, b2, a1, a2).
pub const KOEF_48K: [[f64; 5]; 2] = [
    [
        1.535_124_859_586_97,
        -2.691_696_189_406_38,
        1.198_392_810_852_85,
        -1.690_659_293_182_41,
        0.732_480_774_215_85,
    ],
    [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21],
];

/// Parametre analógového vzoru filtra K (výšková polica: f₀, zisk v dB, Q; horná priepusť: f₀, Q) – hodnoty,
/// ktoré bilineárnou transformáciou pri 48 kHz dajú koeficienty [`KOEF_48K`].
const POLICA: (f64, f64, f64) = (1_681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6);
const PRIEPUST: (f64, f64) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);

/// Bikvadratický filter (priama forma II transponovaná, výpočet v `f64`).
#[derive(Clone, Copy, Debug)]
struct Bikvad {
    k: [f64; 5],
    z1: f64,
    z2: f64,
}

impl Bikvad {
    fn novy(k: [f64; 5]) -> Bikvad {
        Bikvad { k, z1: 0.0, z2: 0.0 }
    }

    fn krok(&mut self, x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.k;
        let y = b0 * x + self.z1;
        self.z1 = b1 * x - a1 * y + self.z2;
        self.z2 = b2 * x - a2 * y;
        y
    }
}

/// Koeficienty filtra K pre frekvenciu vzorkovania `fs`.
pub fn koeficienty_k(fs: f64) -> [[f64; 5]; 2] {
    let (f0, g, q) = POLICA;
    let k = matematika::tan(std::f64::consts::PI * f0 / fs);
    let vh = matematika::mocnina(10.0, g / 20.0);
    let vb = matematika::mocnina(vh, 0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let polica = [
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    ];
    let (f0, q) = PRIEPUST;
    let k = matematika::tan(std::f64::consts::PI * f0 / fs);
    let a0 = 1.0 + k / q + k * k;
    let priepust = [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
    [polica, priepust]
}

/// Absolútna brána (LUFS).
pub const BRANA_ABSOLUTNA: f64 = -70.0;
/// Relatívna brána (LU pod hlasitosťou blokov nad absolútnou bránou).
pub const BRANA_RELATIVNA: f64 = -10.0;
/// Histogram integrovanej hlasitosti: od −70 LUFS po +10 LUFS po 0,01 LU.
const HISTOGRAM_OD: f64 = -70.0;
const HISTOGRAM_KROK: f64 = 0.01;
const HISTOGRAM_BINOV: usize = 8000;

fn lufs(energia: f64) -> f64 {
    if energia <= 0.0 { f64::NEG_INFINITY } else { -0.691 + 10.0 * matematika::log10(energia) }
}

/// Merač hlasitosti prúdu prekladaných kanálov (M, S, I podľa BS.1770 a EBU Tech 3341).
#[derive(Clone, Debug)]
pub struct MeracHlasitosti {
    kanaly: usize,
    vahy: Vec<f64>,
    filtre: Vec<[Bikvad; 2]>,
    /// vzoriek v 100 ms
    podblok: usize,
    v_podbloku: usize,
    sucet_podbloku: f64,
    /// energie posledných 30 podblokov (3 s), najnovší na konci
    podbloky: std::collections::VecDeque<f64>,
    histogram_pocet: Vec<u32>,
    histogram_energia: Vec<f64>,
}

impl MeracHlasitosti {
    /// Merač pre `kanaly` kanálov pri frekvencii `fs`; kanály 4 a 5 (zadné pri 5.1) majú váhu 1,41.
    pub fn novy(kanaly: usize, fs: f64) -> MeracHlasitosti {
        Self::s_vahami(
            (0..kanaly).map(|c| if kanaly >= 5 && (c == 4 || c == 5) { 1.41 } else { 1.0 }).collect(),
            fs,
        )
    }

    /// Merač s váhou pre každý kanál (basový má podľa normy váhu 0).
    pub fn s_vahami(vahy: Vec<f64>, fs: f64) -> MeracHlasitosti {
        let (k, kanaly) = (koeficienty_k(fs), vahy.len());
        MeracHlasitosti {
            kanaly,
            vahy,
            filtre: vec![[Bikvad::novy(k[0]), Bikvad::novy(k[1])]; kanaly],
            podblok: (fs / 10.0).round() as usize,
            v_podbloku: 0,
            sucet_podbloku: 0.0,
            podbloky: std::collections::VecDeque::with_capacity(30),
            histogram_pocet: vec![0; HISTOGRAM_BINOV],
            histogram_energia: vec![0.0; HISTOGRAM_BINOV],
        }
    }

    /// Posun v súbore: okamžitá a krátkodobá hlasitosť sa merajú odznova, integrovaná pokračuje.
    pub fn zabudni_okno(&mut self) {
        self.podbloky.clear();
        (self.sucet_podbloku, self.v_podbloku) = (0.0, 0);
        for f in self.filtre.iter_mut().flatten() {
            (f.z1, f.z2) = (0.0, 0.0);
        }
    }

    /// Pridá prekladané vzorky.
    pub fn pridaj(&mut self, vstup: &[f32]) {
        for ramec in vstup.chunks_exact(self.kanaly) {
            let mut s = 0.0;
            for (c, x) in ramec.iter().enumerate() {
                let [f1, f2] = &mut self.filtre[c];
                let y = f2.krok(f1.krok(*x as f64));
                s += self.vahy[c] * y * y;
            }
            self.sucet_podbloku += s;
            self.v_podbloku += 1;
            if self.v_podbloku == self.podblok {
                self.uzavri_podblok();
            }
        }
    }

    fn uzavri_podblok(&mut self) {
        let e = self.sucet_podbloku / self.podblok as f64;
        (self.sucet_podbloku, self.v_podbloku) = (0.0, 0);
        if self.podbloky.len() == 30 {
            self.podbloky.pop_front();
        }
        self.podbloky.push_back(e);
        // blok 400 ms (posledné 4 podbloky) do histogramu integrovanej hlasitosti
        if self.podbloky.len() >= 4 {
            let blok = self.podbloky.iter().rev().take(4).sum::<f64>() / 4.0;
            let l = lufs(blok);
            if l > BRANA_ABSOLUTNA {
                let i = (((l - HISTOGRAM_OD) / HISTOGRAM_KROK) as usize).min(HISTOGRAM_BINOV - 1);
                self.histogram_pocet[i] += 1;
                self.histogram_energia[i] += blok;
            }
        }
    }

    fn priemer(&self, n: usize) -> Option<f64> {
        (self.podbloky.len() >= n).then(|| lufs(self.podbloky.iter().rev().take(n).sum::<f64>() / n as f64))
    }

    /// Hlasitosť posledných 100 ms (nie je v norme; na včasné rozpoznanie výbuchu).
    pub fn najnovsia(&self) -> Option<f64> {
        self.priemer(1)
    }

    /// Okamžitá hlasitosť M (posledných 400 ms); `None` pred prvými 400 ms.
    pub fn okamzita(&self) -> Option<f64> {
        self.priemer(4)
    }

    /// Krátkodobá hlasitosť S (posledné 3 s); `None` pred prvými 3 s.
    pub fn kratkodoba(&self) -> Option<f64> {
        self.priemer(30)
    }

    /// Integrovaná hlasitosť I od začiatku (brány podľa BS.1770); `None` bez bloku nad absolútnou bránou.
    pub fn integrovana(&self) -> Option<f64> {
        let (pocet, energia): (u64, f64) = self
            .histogram_pocet
            .iter()
            .zip(&self.histogram_energia)
            .fold((0, 0.0), |(p, e), (n, s)| (p + u64::from(*n), e + s));
        if pocet == 0 {
            return None;
        }
        let relativna = lufs(energia / pocet as f64) + BRANA_RELATIVNA;
        let od =
            (((relativna - HISTOGRAM_OD) / HISTOGRAM_KROK).ceil().max(0.0) as usize).min(HISTOGRAM_BINOV);
        let (p, e) = self.histogram_pocet[od..]
            .iter()
            .zip(&self.histogram_energia[od..])
            .fold((0u64, 0.0), |(p, e), (n, s)| (p + u64::from(*n), e + s));
        (p > 0).then(|| lufs(e / p as f64))
    }
}

/// Fázy a odbočky filtra skutočnej špičky.
const TP_FAZ: usize = 4;
const TP_ODBOCIEK: usize = 12;

/// Merač skutočnej špičky (najväčšia absolútna hodnota signálu medzi vzorkami – 4-násobné prevzorkovanie).
#[derive(Clone, Debug)]
pub struct MeracSpicky {
    kanaly: usize,
    filter: [[f32; TP_ODBOCIEK]; TP_FAZ],
    historia: Vec<f32>,
    najvacsia: f32,
}

impl MeracSpicky {
    pub fn novy(kanaly: usize) -> MeracSpicky {
        // sinc × Kaiser (β 8), medza 0,45 · fs pôvodnej frekvencie (prevzorkovaný signál: 0,1125 · 4fs)
        let mut filter = [[0.0f32; TP_ODBOCIEK]; TP_FAZ];
        let n = (TP_FAZ * TP_ODBOCIEK) as f64;
        let i0 = |x: f64| {
            let (mut s, mut c) = (1.0, 1.0);
            for k in 1..40 {
                c *= x / 2.0 / k as f64;
                s += c * c;
            }
            s
        };
        for (p, faza) in filter.iter_mut().enumerate() {
            let mut suma = 0.0;
            let mut riadok = [0.0f64; TP_ODBOCIEK];
            for (j, h) in riadok.iter_mut().enumerate() {
                // čas v pôvodných vzorkách od stredu
                let t = (j as f64 - (TP_ODBOCIEK as f64 / 2.0 - 1.0)) - p as f64 / TP_FAZ as f64;
                let x = std::f64::consts::PI * 0.9 * t;
                let sinc = if x.abs() < 1e-12 { 1.0 } else { matematika::sin(x) / x };
                let u = (t * TP_FAZ as f64) / (n / 2.0);
                let w =
                    if u.abs() >= 1.0 { 0.0 } else { i0(8.0 * matematika::odmocnina(1.0 - u * u)) / i0(8.0) };
                *h = sinc * w;
                suma += *h;
            }
            for (j, h) in riadok.iter().enumerate() {
                faza[j] = (h / suma) as f32;
            }
        }
        MeracSpicky { kanaly, filter, historia: vec![0.0; TP_ODBOCIEK * kanaly], najvacsia: 0.0 }
    }

    /// Pridá vzorky; vráti najväčšiu skutočnú špičku v nich (lineárne).
    pub fn pridaj(&mut self, vstup: &[f32]) -> f32 {
        let k = self.kanaly;
        let mut naj = 0.0f32;
        for ramec in vstup.chunks_exact(k) {
            self.historia.drain(..k);
            self.historia.extend_from_slice(ramec);
            for (c, x) in ramec.iter().enumerate() {
                for faza in &self.filter {
                    let mut s = 0.0f32;
                    for (j, h) in faza.iter().enumerate() {
                        s += self.historia[j * k + c] * h;
                    }
                    naj = naj.max(s.abs());
                }
                naj = naj.max(x.abs());
            }
        }
        self.najvacsia = self.najvacsia.max(naj);
        naj
    }

    /// Koeficienty filtra (4 fázy × 12 odbočiek) – spoločné s obmedzovačom.
    pub(crate) fn filter(&self) -> [[f32; TP_ODBOCIEK]; TP_FAZ] {
        self.filter
    }

    /// Najväčšia skutočná špička od začiatku (lineárne).
    pub fn najvacsia(&self) -> f32 {
        self.najvacsia
    }
}

/// Lineárna hodnota → dBTP / dBFS.
pub fn db(x: f32) -> f64 {
    if x <= 0.0 { f64::NEG_INFINITY } else { 20.0 * matematika::log10(x as f64) }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    fn sinus(f: f64, a: f64, n: usize, faza: f64) -> Vec<f32> {
        (0..n)
            .map(|i| (a * matematika::sin(2.0 * std::f64::consts::PI * f * i as f64 / FS + faza)) as f32)
            .collect()
    }

    fn stereo(x: &[f32]) -> Vec<f32> {
        x.iter().flat_map(|v| [*v, *v]).collect()
    }

    #[test]
    fn filter_k_pri_48_khz_podla_normy() {
        let k = koeficienty_k(FS);
        for (a, b) in k.iter().flatten().zip(KOEF_48K.iter().flatten()) {
            assert!((a - b).abs() < 1e-9, "{a} vs {b}");
        }
        // pri 44,1 kHz iné, ale filter má pri 1 kHz rovnaký zisk (~0,69 dB) – overené cez hlasitosť nižšie
        assert!(koeficienty_k(44_100.0)[1][3] != KOEF_48K[1][3]);
    }

    #[test]
    fn sinus_1khz_minus_23_dbfs_je_minus_23_lufs() {
        // EBU Tech 3341, skúška 1: stereo sínus 1 kHz, −23 dBFS, 20 s → I = −23,0 ± 0,1 LUFS
        let a = matematika::mocnina(10.0, -23.0 / 20.0);
        for fs in [48_000.0, 44_100.0] {
            let n = (20.0 * fs) as usize;
            let x: Vec<f32> = (0..n)
                .map(|i| (a * matematika::sin(2.0 * std::f64::consts::PI * 1000.0 * i as f64 / fs)) as f32)
                .collect();
            let mut m = MeracHlasitosti::novy(2, fs);
            m.pridaj(&stereo(&x));
            let i = m.integrovana().unwrap();
            assert!((i + 23.0).abs() <= 0.1, "fs {fs}: I = {i:.2}");
            assert!((m.kratkodoba().unwrap() + 23.0).abs() <= 0.1);
            assert!((m.okamzita().unwrap() + 23.0).abs() <= 0.1);
        }
    }

    #[test]
    fn brany_integrovanej_hlasitosti() {
        // EBU Tech 3341, skúška 3 a 4: 10 s −36 dBFS, 60 s −23, 10 s −36 → −23,0 (relatívna brána);
        // ticho −72 dBFS (pod absolútnou bránou) sa neráta
        let db = |d: f64| matematika::mocnina(10.0, d / 20.0);
        let mut m = MeracHlasitosti::novy(2, FS);
        for (s, d) in [(10.0, -72.0), (10.0, -36.0), (60.0, -23.0), (10.0, -36.0), (10.0, -72.0)] {
            m.pridaj(&stereo(&sinus(1000.0, db(d), (s * FS) as usize, 0.0)));
        }
        let i = m.integrovana().unwrap();
        assert!((i + 23.0).abs() <= 0.1, "I = {i:.2}");
        let ticho = MeracHlasitosti::novy(1, FS);
        assert_eq!(ticho.integrovana(), None);
        assert_eq!(ticho.okamzita(), None);
    }

    #[test]
    fn skutocna_spicka_medzi_vzorkami() {
        // sínus fs/4 s fázou 45°: vzorky ±0,354, skutočná špička 0,5
        let x = sinus(12_000.0, 0.5, 4800, std::f64::consts::FRAC_PI_4);
        let vzorky = x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!((vzorky - 0.3536).abs() < 0.001);
        let mut m = MeracSpicky::novy(1);
        let tp = m.pridaj(&x);
        assert!((db(tp) - db(0.5)).abs() <= 0.3, "skutočná špička {:.2} dBTP", db(tp));
        // nízky tón: skutočná špička = vzorková
        let mut m = MeracSpicky::novy(2);
        let tp = m.pridaj(&stereo(&sinus(100.0, 0.25, 4800, 0.0)));
        assert!((db(tp) - db(0.25)).abs() <= 0.05);
        assert_eq!(m.najvacsia(), tp);
    }
}
