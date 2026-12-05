//! **Banky QMF pre SBR** – komplexná analýza s 32 pásmami (výstup AAC jadra) a syntéza so 64 pásmami (výstup
//! s dvojnásobnou frekvenciou). Podľa WG11 N5203 (FPDAM 1) kap. 5.4 [F]: analýza `z[n] = x[n]·c[2n]`, jadro
//! `2·exp(iπ(k+½)(2n−½)/64)`; syntéza jadro `exp(iπ(k+½)(2n−255)/128)/64`, `w[n] = g[n]·c[n]` – celkový zisk 1.
//! Okno `c` je v číslovaní MPEG ([`OKNO_QMF_MPEG`], posunuté o 1 voči DRM tab. I.1 – zistil H24).
//!
//! **Zmerané (skúšky):** analýza → dolných 32 pásiem syntézy dá vstup prevzorkovaný na dvojnásobok – zisk 0,998–1,002,
//! zvyšok (aliasy, zvlnenie) −71 až −78 dB, oneskorenie presne 578 výstupných vzoriek (H24 aj výťah: 578).
//!
//! Obe banky idú cez vlastnú FFT (analýza dĺžky 64, syntéza 128) – zhoda s priamym súčtom v skúškach; na x86
//! zmerané asi 6× rýchlejšia syntéza než priamy súčet.

use crate::tabulky::sbr::{MIERKA_ANALYZY, MIERKA_SYNTEZY, OKNO_QMF_MPEG};

/// Pásiem analýzy (nízke pásmo AAC jadra).
pub const PASIEM_ANALYZY: usize = 32;
/// Pásiem syntézy.
pub const PASIEM_SYNTEZY: usize = 64;

/// Komplexná vzorka v doméne QMF.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Komplex {
    pub re: f32,
    pub im: f32,
}

impl Komplex {
    pub const NULA: Komplex = Komplex { re: 0.0, im: 0.0 };

    pub fn new(re: f32, im: f32) -> Komplex {
        Komplex { re, im }
    }

    /// Druhá mocnina absolútnej hodnoty (energia).
    pub fn energia(self) -> f32 {
        self.re * self.re + self.im * self.im
    }

    /// Komplexne združené číslo.
    pub fn zdruzene(self) -> Komplex {
        Komplex { re: self.re, im: -self.im }
    }

    /// Násobok reálnym číslom.
    pub fn krat(self, a: f32) -> Komplex {
        Komplex { re: self.re * a, im: self.im * a }
    }
}

impl std::ops::Add for Komplex {
    type Output = Komplex;
    fn add(self, b: Komplex) -> Komplex {
        Komplex { re: self.re + b.re, im: self.im + b.im }
    }
}

impl std::ops::Sub for Komplex {
    type Output = Komplex;
    fn sub(self, b: Komplex) -> Komplex {
        Komplex { re: self.re - b.re, im: self.im - b.im }
    }
}

impl std::ops::Mul for Komplex {
    type Output = Komplex;
    fn mul(self, b: Komplex) -> Komplex {
        Komplex { re: self.re * b.re - self.im * b.im, im: self.re * b.im + self.im * b.re }
    }
}

/// Analýza QMF: na každých 32 nových vzoriek 32 komplexných hodnôt (jeden podvzorok).
///
/// `X[k] = 2·Σ_n u[n]·e^{iπ(k+½)(2n−½)/64}` sa počíta rýchlo (vlastné odvodenie, overené skúškou):
/// `X[k] = 2·e^{−iπ(2k+1)/256}·W[k]`, `W` = FFT dĺžky 64 z `u[n]·e^{iπn/64}`.
#[derive(Debug, Clone)]
pub struct AnalyzaQmf {
    /// zásobník 320 vzoriek, najnovšia na indexe 0
    x: Box<[f32; 320]>,
    /// okno pre analýzu (každý druhý koeficient)
    okno: Box<[f32; 320]>,
    fft: Fft<64>,
    /// `e^{iπn/64}` (n < 64) a `mierka·e^{−iπ(2k+1)/256}` (k < 32)
    pred: Box<[Komplex; 64]>,
    po: Box<[Komplex; PASIEM_ANALYZY]>,
}

impl AnalyzaQmf {
    pub fn nova() -> AnalyzaQmf {
        let mut okno = Box::new([0f32; 320]);
        for (n, o) in okno.iter_mut().enumerate() {
            *o = OKNO_QMF_MPEG[2 * n] as f32;
        }
        let mut pred = Box::new([Komplex::NULA; 64]);
        for (n, p) in pred.iter_mut().enumerate() {
            let u = std::f64::consts::PI * n as f64 / 64.0;
            *p = Komplex::new(u.cos() as f32, u.sin() as f32);
        }
        let mut po = Box::new([Komplex::NULA; PASIEM_ANALYZY]);
        for (k, p) in po.iter_mut().enumerate() {
            let u = -std::f64::consts::PI * (2 * k + 1) as f64 / 256.0;
            *p = Komplex::new((MIERKA_ANALYZY * u.cos()) as f32, (MIERKA_ANALYZY * u.sin()) as f32);
        }
        AnalyzaQmf { x: Box::new([0.0; 320]), okno, fft: Fft::nova(), pred, po }
    }

    /// Vynuluje zásobník (nový tok, posun).
    pub fn vynuluj(&mut self) {
        self.x.fill(0.0);
    }

    /// Jeden podvzorok: `vstup` = 32 nových vzoriek v časovom poradí → `vystup[k]`, k < 32.
    pub fn podvzorok(&mut self, vstup: &[f32], vystup: &mut [Komplex; PASIEM_ANALYZY]) {
        debug_assert_eq!(vstup.len(), 32);
        self.x.copy_within(0..288, 32);
        for (n, &v) in vstup.iter().enumerate() {
            self.x[31 - n] = v;
        }
        let mut a = [Komplex::NULA; 64];
        for (n, (a, p)) in a.iter_mut().zip(self.pred.iter()).enumerate() {
            let mut s = 0.0;
            for j in 0..5 {
                let i = n + 64 * j;
                s += self.x[i] * self.okno[i];
            }
            *a = p.krat(s);
        }
        self.fft.transformuj(&mut a);
        for ((v, a), p) in vystup.iter_mut().zip(a.iter()).zip(self.po.iter()) {
            *v = *a * *p;
        }
    }
}

impl Default for AnalyzaQmf {
    fn default() -> Self {
        Self::nova()
    }
}

/// Komplexná FFT dĺžky `N` (mocnina 2, radix 2, vlastná) so znamienkom `e^{+i2πkn/N}`.
#[derive(Debug, Clone)]
struct Fft<const N: usize> {
    /// `e^{+i2πj/N}`, j < N/2
    w: Vec<Komplex>,
    /// obrátené poradie bitov
    obrat: Vec<u16>,
}

impl<const N: usize> Fft<N> {
    fn nova() -> Fft<N> {
        let bitov = N.trailing_zeros();
        let w = (0..N / 2)
            .map(|j| {
                let u = 2.0 * std::f64::consts::PI * j as f64 / N as f64;
                Komplex::new(u.cos() as f32, u.sin() as f32)
            })
            .collect();
        let obrat = (0..N).map(|i| (i as u16).reverse_bits() >> (16 - bitov)).collect();
        Fft { w, obrat }
    }

    fn transformuj(&self, a: &mut [Komplex; N]) {
        for i in 0..N {
            let j = usize::from(self.obrat[i]);
            if j > i {
                a.swap(i, j);
            }
        }
        let mut dlzka = 2;
        while dlzka <= N {
            let pol = dlzka / 2;
            let krok = N / dlzka;
            for i in (0..N).step_by(dlzka) {
                for j in 0..pol {
                    let t = a[i + j + pol] * self.w[j * krok];
                    let u = a[i + j];
                    a[i + j] = u + t;
                    a[i + j + pol] = u - t;
                }
            }
            dlzka *= 2;
        }
    }
}

/// Syntéza QMF: z 64 komplexných hodnôt podvzorku 64 výstupných vzoriek.
///
/// Matica `v[n] = (1/64)·Σ_k Re(X[k]·e^{iπ(k+½)(2n−255)/128})` sa počíta rýchlo (vlastné odvodenie, overené skúškou
/// proti priamemu súčtu): `v[n] = Re(−e^{iπ(n+½)/128}·W[n])`, kde `W` je FFT dĺžky 128 z `X[k]·e^{iπk/128}/64`
/// (k < 64, zvyšok nuly).
#[derive(Debug, Clone)]
pub struct SyntezaQmf {
    /// zásobník `V` (1280), najnovšie na začiatku
    v: Box<[f32; 1280]>,
    okno: Box<[f32; 640]>,
    fft: Fft<128>,
    /// `e^{iπk/128}·mierka` (k < 64) a `−e^{iπ(n+½)/128}` (n < 128)
    pred: Box<[Komplex; 64]>,
    po: Box<[Komplex; 128]>,
}

impl Default for SyntezaQmf {
    fn default() -> Self {
        Self::nova()
    }
}

impl SyntezaQmf {
    pub fn nova() -> SyntezaQmf {
        let mut okno = Box::new([0f32; 640]);
        for (o, c) in okno.iter_mut().zip(OKNO_QMF_MPEG.iter()) {
            *o = *c as f32;
        }
        let mut pred = Box::new([Komplex::NULA; 64]);
        for (k, p) in pred.iter_mut().enumerate() {
            let u = std::f64::consts::PI * k as f64 / 128.0;
            *p = Komplex::new((u.cos() * MIERKA_SYNTEZY) as f32, (u.sin() * MIERKA_SYNTEZY) as f32);
        }
        let mut po = Box::new([Komplex::NULA; 128]);
        for (n, p) in po.iter_mut().enumerate() {
            let u = std::f64::consts::PI * (n as f64 + 0.5) / 128.0;
            *p = Komplex::new(-u.cos() as f32, -u.sin() as f32);
        }
        SyntezaQmf { v: Box::new([0.0; 1280]), okno, fft: Fft::nova(), pred, po }
    }

    pub fn vynuluj(&mut self) {
        self.v.fill(0.0);
    }

    /// Jeden podvzorok: `vstup[k]`, k < 64 → 64 vzoriek do `vystup`.
    pub fn podvzorok(&mut self, vstup: &[Komplex; PASIEM_SYNTEZY], vystup: &mut [f32]) {
        debug_assert_eq!(vystup.len(), 64);
        self.v.copy_within(0..1152, 128);
        let mut a = [Komplex::NULA; 128];
        for ((a, x), p) in a.iter_mut().zip(vstup.iter()).zip(self.pred.iter()) {
            *a = *x * *p;
        }
        self.fft.transformuj(&mut a);
        for ((v, a), p) in self.v.iter_mut().zip(a.iter()).zip(self.po.iter()) {
            *v = p.re * a.re - p.im * a.im;
        }
        for (i, y) in vystup.iter_mut().enumerate() {
            let mut s = 0.0f32;
            for j in 0..5 {
                // g[128j + i] = v[256j + i], g[128j + 64 + i] = v[256j + 192 + i]
                s += self.v[256 * j + i] * self.okno[128 * j + i];
                s += self.v[256 * j + 192 + i] * self.okno[128 * j + 64 + i];
            }
            *y = s;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Analýza → dolných 32 pásiem syntézy (horné nuly) = vstup prevzorkovaný na dvojnásobok s oneskorením;
    /// meria zisk a zvyšok (aliasy) pre sínusovku.
    fn rekonstrukcia(f: f64) -> (f64, f64) {
        let mut a = AnalyzaQmf::nova();
        let mut s = SyntezaQmf::nova();
        let ramcov = 200;
        let vstup: Vec<f32> =
            (0..32 * ramcov).map(|n| (2.0 * std::f64::consts::PI * f * n as f64).sin() as f32).collect();
        let mut vystup = vec![0f32; 64 * ramcov];
        let mut x = [Komplex::NULA; PASIEM_ANALYZY];
        let mut y = [Komplex::NULA; PASIEM_SYNTEZY];
        for r in 0..ramcov {
            a.podvzorok(&vstup[32 * r..32 * r + 32], &mut x);
            y[..32].copy_from_slice(&x);
            s.podvzorok(&y, &mut vystup[64 * r..64 * r + 64]);
        }
        // fit sínusu a kosínusu s frekvenciou f/2 (výstup má dvojnásobnú frekvenciu) metódou najmenších štvorcov
        // od ustálenia; zvyšok = všetko, čo nie je tón (aliasy, zvlnenie)
        let (od, w) = (2000, f / 2.0);
        let (mut ss, mut sc, mut cc, mut ys, mut yc) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (m, &y) in vystup.iter().enumerate().skip(od) {
            let t = 2.0 * std::f64::consts::PI * w * m as f64;
            let (si, co, y) = (t.sin(), t.cos(), f64::from(y));
            ss += si * si;
            sc += si * co;
            cc += co * co;
            ys += y * si;
            yc += y * co;
        }
        let det = ss * cc - sc * sc;
        let (a, b) = ((ys * cc - yc * sc) / det, (yc * ss - ys * sc) / det);
        let (mut zvysok, mut ton) = (0.0, 0.0);
        for (m, &y) in vystup.iter().enumerate().skip(od) {
            let t = 2.0 * std::f64::consts::PI * w * m as f64;
            let fit = a * t.sin() + b * t.cos();
            ton += fit * fit;
            zvysok += (f64::from(y) - fit).powi(2);
        }
        ((a * a + b * b).sqrt(), 10.0 * (zvysok.max(1e-30) / ton).log10())
    }

    /// Rýchla analýza = priamy súčet podľa N5203 obr. 4.
    #[test]
    fn analyza_rychla_rovna_priamej() {
        let mut a = AnalyzaQmf::nova();
        let mut st = 7u32;
        let mut x = [Komplex::NULA; PASIEM_ANALYZY];
        let mut vzorky = vec![0f32; 320];
        for r in 0..10 {
            let vstup: Vec<f32> = (0..32)
                .map(|_| {
                    st = st.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (st >> 8) as f32 / (1u32 << 24) as f32 - 0.5
                })
                .collect();
            a.podvzorok(&vstup, &mut x);
            vzorky.splice(0..0, vstup.iter().rev().copied());
            vzorky.truncate(320);
            if r < 9 {
                continue;
            }
            for (k, xk) in x.iter().enumerate() {
                let (mut re, mut im) = (0f64, 0f64);
                for n in 0..64 {
                    let u: f64 =
                        (0..5).map(|j| f64::from(vzorky[n + 64 * j]) * OKNO_QMF_MPEG[2 * (n + 64 * j)]).sum();
                    let f = std::f64::consts::PI * (k as f64 + 0.5) * (2.0 * n as f64 - 0.5) / 64.0;
                    re += 2.0 * u * f.cos();
                    im += 2.0 * u * f.sin();
                }
                assert!(
                    (f64::from(xk.re) - re).abs() < 1e-5 && (f64::from(xk.im) - im).abs() < 1e-5,
                    "k {k}"
                );
            }
        }
    }

    /// Rýchla syntéza = priamy súčet podľa N5203 obr. 5.
    #[test]
    fn synteza_rychla_rovna_priamej() {
        let mut s = SyntezaQmf::nova();
        let mut st = 5u32;
        let mut nahodne = || {
            st = st.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (st >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        let x: [Komplex; PASIEM_SYNTEZY] = std::array::from_fn(|_| Komplex::new(nahodne(), nahodne()));
        let mut v = vec![0f32; 64];
        s.podvzorok(&x, &mut v);
        for n in 0..128 {
            let mut priamo = 0f64;
            for (k, xk) in x.iter().enumerate() {
                let u = std::f64::consts::PI * (k as f64 + 0.5) * (2.0 * n as f64 - 255.0) / 128.0;
                priamo += (f64::from(xk.re) * u.cos() - f64::from(xk.im) * u.sin()) / 64.0;
            }
            assert!((f64::from(s.v[n]) - priamo).abs() < 2e-6, "n {n}: {} vs {priamo}", s.v[n]);
        }
    }

    #[test]
    fn rekonstrukcia_zisk_1() {
        for f in [0.013, 0.07, 0.21, 0.37] {
            let (zisk, zvysok_db) = rekonstrukcia(f);
            assert!((zisk - 1.0).abs() < 0.005, "f {f}: zisk {zisk}");
            // zmerané: zisk 0,999–1,002, zvyšok −71 až −78 dB
            assert!(zvysok_db < -70.0, "f {f}: zvyšok {zvysok_db:.1} dB");
        }
    }

    /// Oneskorenie celej cesty z odozvy na impulz: ťažisko energie aj vrchol ≈ 578 výstupných vzoriek (výťah
    /// kap. 2.3 a H24: 578); vrchol ≈ 1 a súčet ≈ 2 (impulz prevzorkovaný na dvojnásobok so ziskom 1).
    #[test]
    fn oneskorenie_cesty() {
        let mut a = AnalyzaQmf::nova();
        let mut s = SyntezaQmf::nova();
        let ramcov = 40;
        let mut vstup = vec![0f32; 32 * ramcov];
        vstup[320] = 1.0; // výstupný čas 640
        let mut vystup = vec![0f32; 64 * ramcov];
        let mut x = [Komplex::NULA; PASIEM_ANALYZY];
        let mut y = [Komplex::NULA; PASIEM_SYNTEZY];
        for r in 0..ramcov {
            a.podvzorok(&vstup[32 * r..32 * r + 32], &mut x);
            y[..32].copy_from_slice(&x);
            s.podvzorok(&y, &mut vystup[64 * r..64 * r + 64]);
        }
        let (mut e, mut m1, mut vrchol) = (0f64, 0f64, (0usize, 0f32));
        for (i, &v) in vystup.iter().enumerate() {
            let v2 = f64::from(v).powi(2);
            e += v2;
            m1 += i as f64 * v2;
            if v.abs() > vrchol.1.abs() {
                vrchol = (i, v);
            }
        }
        let tazisko = m1 / e - 640.0;
        assert!((577.0..579.0).contains(&tazisko), "ťažisko {tazisko:.2}");
        assert_eq!(vrchol.0 - 640, 578);
        assert!((vrchol.1 - 1.0).abs() < 0.01, "vrchol {}", vrchol.1);
        let sucet: f32 = vystup.iter().sum();
        assert!((sucet - 2.0).abs() < 0.02, "súčet {sucet}");
    }
}

#[cfg(test)]
mod meranie {
    use super::*;

    /// Len ručne: `cargo test --release -- --ignored meranie_qmf --nocapture`.
    #[test]
    #[ignore]
    fn meranie_qmf() {
        let mut a = AnalyzaQmf::nova();
        let mut s = SyntezaQmf::nova();
        let vstup = vec![0.1f32; 32];
        let mut x = [Komplex::NULA; PASIEM_ANALYZY];
        let mut y = [Komplex::new(0.1, 0.2); PASIEM_SYNTEZY];
        let mut v = vec![0f32; 64];
        let t = std::time::Instant::now();
        for _ in 0..2000 * 32 {
            a.podvzorok(&vstup, &mut x);
        }
        let ta = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        for _ in 0..2000 * 32 {
            y[0] = x[0];
            s.podvzorok(&y, &mut v);
        }
        let ts = t.elapsed().as_secs_f64();
        eprintln!("2000 rámcov: analýza {ta:.3} s, syntéza {ts:.3} s");
    }
}
