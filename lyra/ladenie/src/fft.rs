//! **Rýchla Fourierova transformácia** (krok L2 z H433).
//!
//! - [`Fft`]: komplexná FFT dĺžky N = 2^k, iteratívna radix 2 s obrátením bitov (Cooley a Tukey 1965). Dopredná
//!   s jadrom e^(−j2πnk/N), spätná s e^(+j2πnk/N) a **bez** delenia N (delí volajúci – vokodér to spojí s oknom).
//! - [`RealnaFft`]: reálna postupnosť dĺžky N cez komplexnú FFT dĺžky N/2 – párne vzorky ako reálna a nepárne ako
//!   imaginárna časť, potom rozdelenie spektra (napr. Sorensen a kol., IEEE TASSP 35(6), 1987; Brigham, The Fast
//!   Fourier Transform, 1974). Výstup N/2 + 1 komplexných zložiek (0 … Nyquist).
//!
//! Otáčacie činitele sa počítajú raz v `f64` funkciami [`orchidea_jadro::matematika`] a uložia v `f32`.

use orchidea_jadro::matematika;

/// Komplexné číslo v `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Komplex {
    pub re: f32,
    pub im: f32,
}

impl Komplex {
    pub const NULA: Komplex = Komplex { re: 0.0, im: 0.0 };

    pub fn novy(re: f32, im: f32) -> Komplex {
        Komplex { re, im }
    }

    /// e^(j·uhol), výpočet v `f64`.
    pub fn jednotkovy(uhol: f64) -> Komplex {
        Komplex { re: matematika::cos(uhol) as f32, im: matematika::sin(uhol) as f32 }
    }

    pub fn nasob(self, o: Komplex) -> Komplex {
        Komplex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }

    pub fn zdruzeny(self) -> Komplex {
        Komplex { re: self.re, im: -self.im }
    }

    pub fn plus(self, o: Komplex) -> Komplex {
        Komplex { re: self.re + o.re, im: self.im + o.im }
    }

    pub fn minus(self, o: Komplex) -> Komplex {
        Komplex { re: self.re - o.re, im: self.im - o.im }
    }

    pub fn krat(self, k: f32) -> Komplex {
        Komplex { re: self.re * k, im: self.im * k }
    }

    /// |z|²
    pub fn vykon(self) -> f32 {
        self.re * self.re + self.im * self.im
    }
}

/// Plán komplexnej FFT dĺžky N (mocnina 2, aspoň 2).
#[derive(Clone, Debug)]
pub struct Fft {
    n: usize,
    obrat: Vec<u32>,
    /// e^(−j2πk/N) pre k < N/2
    otocenia: Vec<Komplex>,
}

impl Fft {
    /// Nový plán; `None`, keď N nie je mocnina 2 alebo je menšie ako 2.
    pub fn nova(n: usize) -> Option<Fft> {
        if n < 2 || !n.is_power_of_two() {
            return None;
        }
        let bity = n.trailing_zeros();
        let obrat = (0..n as u32).map(|i| i.reverse_bits() >> (32 - bity)).collect();
        let otocenia = (0..n / 2)
            .map(|k| Komplex::jednotkovy(-2.0 * std::f64::consts::PI * k as f64 / n as f64))
            .collect();
        Some(Fft { n, obrat, otocenia })
    }

    pub fn dlzka(&self) -> usize {
        self.n
    }

    /// Dopredná FFT na mieste (`x.len()` = N).
    pub fn dopredna(&self, x: &mut [Komplex]) {
        self.transformuj(x, false);
    }

    /// Spätná FFT na mieste, bez delenia N.
    pub fn spatna(&self, x: &mut [Komplex]) {
        self.transformuj(x, true);
    }

    fn transformuj(&self, x: &mut [Komplex], spatna: bool) {
        assert_eq!(x.len(), self.n, "dĺžka vstupu FFT");
        for i in 0..self.n {
            let j = self.obrat[i] as usize;
            if j > i {
                x.swap(i, j);
            }
        }
        let mut dlzka = 2;
        while dlzka <= self.n {
            let pol = dlzka / 2;
            let krok = self.n / dlzka;
            for zaciatok in (0..self.n).step_by(dlzka) {
                for k in 0..pol {
                    let w = self.otocenia[k * krok];
                    let w = if spatna { w.zdruzeny() } else { w };
                    let a = x[zaciatok + k];
                    let b = x[zaciatok + k + pol].nasob(w);
                    x[zaciatok + k] = a.plus(b);
                    x[zaciatok + k + pol] = a.minus(b);
                }
            }
            dlzka *= 2;
        }
    }
}

/// Plán reálnej FFT dĺžky N (mocnina 2, aspoň 4).
#[derive(Clone, Debug)]
pub struct RealnaFft {
    n: usize,
    polovica: Fft,
    /// e^(−j2πk/N) pre k ≤ N/2
    w: Vec<Komplex>,
    pracovna: Vec<Komplex>,
}

impl RealnaFft {
    pub fn nova(n: usize) -> Option<RealnaFft> {
        if n < 4 || !n.is_power_of_two() {
            return None;
        }
        let w = (0..=n / 2)
            .map(|k| Komplex::jednotkovy(-2.0 * std::f64::consts::PI * k as f64 / n as f64))
            .collect();
        Some(RealnaFft { n, polovica: Fft::nova(n / 2)?, w, pracovna: vec![Komplex::NULA; n / 2] })
    }

    pub fn dlzka(&self) -> usize {
        self.n
    }

    /// Spektrum reálneho vstupu `x` (dĺžka N) do `y` (dĺžka N/2 + 1): X(k) = Σ x(n) e^(−j2πnk/N).
    pub fn dopredna(&mut self, x: &[f32], y: &mut [Komplex]) {
        let (n, h) = (self.n, self.n / 2);
        assert!(x.len() == n && y.len() == h + 1, "dĺžky reálnej FFT");
        for i in 0..h {
            self.pracovna[i] = Komplex::novy(x[2 * i], x[2 * i + 1]);
        }
        self.polovica.dopredna(&mut self.pracovna);
        let z = &self.pracovna;
        // Z(k) = E(k) + j·O(k); E(k) = (Z(k) + Z*(h−k))/2, O(k) = −j (Z(k) − Z*(h−k))/2; X(k) = E(k) + W^k O(k)
        y[0] = Komplex::novy(z[0].re + z[0].im, 0.0);
        y[h] = Komplex::novy(z[0].re - z[0].im, 0.0);
        for k in 1..h {
            let a = z[k];
            let b = z[h - k].zdruzeny();
            let e = a.plus(b).krat(0.5);
            let d = a.minus(b).krat(0.5);
            let o = Komplex::novy(d.im, -d.re);
            y[k] = e.plus(self.w[k].nasob(o));
        }
    }

    /// Spätná transformácia spektra `y` (N/2 + 1 zložiek reálneho signálu) do `x` (dĺžka N), **bez** delenia N:
    /// x(n) = Σ_k X(k) e^(+j2πnk/N) cez celé spektrum (združená symetria).
    pub fn spatna(&mut self, y: &[Komplex], x: &mut [f32]) {
        let (n, h) = (self.n, self.n / 2);
        assert!(x.len() == n && y.len() == h + 1, "dĺžky reálnej FFT");
        // opak rozdelenia: E(k) = (X(k) + X*(h−k))/2, O(k) = (X(k) − X*(h−k))·W^(−k)/2, Z(k) = E(k) + j·O(k)
        for k in 0..h {
            let a = y[k];
            let b = y[h - k].zdruzeny();
            let e = a.plus(b).krat(0.5);
            let o = a.minus(b).krat(0.5).nasob(self.w[k].zdruzeny());
            self.pracovna[k] = Komplex::novy(e.re - o.im, e.im + o.re);
        }
        self.polovica.spatna(&mut self.pracovna);
        for i in 0..h {
            // spätná FFT polovičnej dĺžky dá h·z(n); celé spektrum by dalo N·x – preto × 2
            x[2 * i] = 2.0 * self.pracovna[i].re;
            x[2 * i + 1] = 2.0 * self.pracovna[i].im;
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn dft(x: &[f64]) -> Vec<(f64, f64)> {
        let n = x.len();
        (0..=n / 2)
            .map(|k| {
                x.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, v)| {
                    let u = -2.0 * std::f64::consts::PI * (i * k % n) as f64 / n as f64;
                    (re + v * u.cos(), im + v * u.sin())
                })
            })
            .collect()
    }

    fn pseudonahodne(n: usize, semienko: u64) -> Vec<f32> {
        let mut s = semienko;
        (0..n)
            .map(|_| {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                ((s >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
            })
            .collect()
    }

    #[test]
    fn neplatne_dlzky() {
        assert!(Fft::nova(0).is_none() && Fft::nova(1).is_none() && Fft::nova(12).is_none());
        assert!(RealnaFft::nova(2).is_none() && RealnaFft::nova(48).is_none());
        assert_eq!(Fft::nova(8).unwrap().dlzka(), 8);
    }

    #[test]
    fn komplexna_proti_priamemu_vypoctu_a_spat() {
        for n in [2usize, 4, 16, 256] {
            let f = Fft::nova(n).unwrap();
            let re = pseudonahodne(n, 1);
            let im = pseudonahodne(n, 2);
            let mut x: Vec<Komplex> = re.iter().zip(&im).map(|(a, b)| Komplex::novy(*a, *b)).collect();
            f.dopredna(&mut x);
            for (k, z) in x.iter().enumerate() {
                let (mut sr, mut si) = (0.0f64, 0.0f64);
                for i in 0..n {
                    let u = -2.0 * std::f64::consts::PI * (i * k % n) as f64 / n as f64;
                    let (c, s) = (u.cos(), u.sin());
                    sr += re[i] as f64 * c - im[i] as f64 * s;
                    si += re[i] as f64 * s + im[i] as f64 * c;
                }
                assert!(
                    (z.re as f64 - sr).abs() < 1e-4 * n as f64 && (z.im as f64 - si).abs() < 1e-4 * n as f64
                );
            }
            f.spatna(&mut x);
            for i in 0..n {
                assert!(
                    (x[i].re / n as f32 - re[i]).abs() < 1e-5 && (x[i].im / n as f32 - im[i]).abs() < 1e-5
                );
            }
        }
    }

    #[test]
    fn realna_proti_priamemu_vypoctu_a_spat() {
        for n in [4usize, 8, 64, 4096] {
            let mut f = RealnaFft::nova(n).unwrap();
            let x = pseudonahodne(n, n as u64);
            let mut y = vec![Komplex::NULA; n / 2 + 1];
            f.dopredna(&x, &mut y);
            let presne = dft(&x.iter().map(|v| *v as f64).collect::<Vec<_>>());
            let mut najvacsia = 0.0f64;
            for (z, (r, i)) in y.iter().zip(&presne) {
                najvacsia = najvacsia.max((z.re as f64 - r).abs()).max((z.im as f64 - i).abs());
            }
            // chyba f32 rastie ~ log N; spektrum má veľkosť ~ √N
            assert!(najvacsia < 2e-6 * n as f64 * (n as f64).log2(), "N {n}: {najvacsia}");
            assert_eq!((y[0].im, y[n / 2].im), (0.0, 0.0));
            let mut z = vec![0.0f32; n];
            f.spatna(&y, &mut z);
            let chyba = x.iter().zip(&z).map(|(a, b)| (a - b / n as f32).abs()).fold(0.0f32, f32::max);
            assert!(chyba < 1e-5, "N {n}: {chyba}");
        }
    }

    #[test]
    fn sinus_v_jednom_kanali_a_rovnaky_vysledok() {
        let n = 1024;
        let mut f = RealnaFft::nova(n).unwrap();
        let x: Vec<f32> = (0..n)
            .map(|i| matematika::sin(2.0 * std::f64::consts::PI * 37.0 * i as f64 / n as f64) as f32)
            .collect();
        let mut y = vec![Komplex::NULA; n / 2 + 1];
        f.dopredna(&x, &mut y);
        for (k, z) in y.iter().enumerate() {
            let v = z.vykon().sqrt();
            if k == 37 {
                assert!((v - n as f32 / 2.0).abs() < 0.01, "{v}");
            } else {
                assert!(v < 1e-3, "kanál {k}: {v}");
            }
        }
        // ten istý vstup = bitovo ten istý výstup (žiadna náhoda, žiadne poradie vlákien)
        let mut y2 = vec![Komplex::NULA; n / 2 + 1];
        f.dopredna(&x, &mut y2);
        assert_eq!(y, y2);
    }
}
