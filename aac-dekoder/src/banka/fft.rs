//! Komplexná rýchla Fourierova transformácia (FFT) dĺžky 2^k – jadro rýchlej IMDCT.
//!
//! Postup (odvodený z definície `X[k] = Σ_j x[j]·e^(−2πijk/n)`, nie z cudzieho kódu): decimácia v čase
//! (Cooley–Tukey) bez rekurzie. Vstup sa uloží v obrátenom poradí bitov indexu – každý úsek dĺžky `h` potom
//! obsahuje vstup podpostupnosti, ktorej DFT sa z neho postupne vypočíta. Prechody so základom 4 (radix-4)
//! spájajú štyri susedné úseky dĺžky `h` (DFT podpostupností s indexom ≡ 0, 2, 1, 3 mod 4) do úseku `4h`:
//!
//! `X[k + q·h] = A[k] + (−i)^(2q)·W^(2k)·B[k] + (−i)^q·W^k·C[k] + (−i)^(3q)·W^(3k)·D[k]`, `W = e^(−2πi/(4h))`,
//!
//! teda tri komplexné násobenia na štyri výstupy. Ak je `log2 n` nepárny, najprv prebehne jeden prechod so
//! základom 2. Otočenia (twiddle) `W^k` sa vypočítajú raz deterministickou matematikou jadra (`f64`, jedno
//! zaokrúhlenie na `f32`) – výsledok je na každej platforme bitovo rovnaký.

use core::ops::{Add, Sub};
use orchidea_jadro::matematika;

/// Komplexné číslo v `f32`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Komplex {
    pub re: f32,
    pub im: f32,
}

impl Komplex {
    /// Komplexný súčin.
    #[inline]
    pub fn nasob(self, o: Komplex) -> Komplex {
        Komplex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }

    /// `e^(i·uhol)` vypočítané v `f64` a zaokrúhlené raz.
    pub fn jednotkovy(uhol: f64) -> Komplex {
        Komplex { re: matematika::cos(uhol) as f32, im: matematika::sin(uhol) as f32 }
    }
}

impl Add for Komplex {
    type Output = Komplex;
    #[inline]
    fn add(self, o: Komplex) -> Komplex {
        Komplex { re: self.re + o.re, im: self.im + o.im }
    }
}

impl Sub for Komplex {
    type Output = Komplex;
    #[inline]
    fn sub(self, o: Komplex) -> Komplex {
        Komplex { re: self.re - o.re, im: self.im - o.im }
    }
}

/// Plán FFT dĺžky `n = 2^k`: obrátené poradie bitov a otočenia všetkých prechodov radix-4.
#[derive(Clone, Debug)]
pub struct PlanFft {
    n: usize,
    /// `obrat[j]` = index `j` s obráteným poradím `log2 n` bitov.
    obrat: Vec<u32>,
    /// `log2 n` je nepárny → najprv prechod so základom 2.
    radix2: bool,
    /// Otočenia `[W^k, W^(2k), W^(3k)]`, `k < h`, pre prechody radix-4 za sebou (h rastie 4-krát).
    otocenia: Vec<[Komplex; 3]>,
}

impl PlanFft {
    /// Plán pre dĺžku `n` – mocninu dvoch (n ≥ 1).
    pub fn novy(n: usize) -> PlanFft {
        assert!(n.is_power_of_two(), "FFT: dĺžka {n} nie je mocnina dvoch");
        let bity = n.trailing_zeros();
        let obrat =
            (0..n as u32).map(|j| if bity == 0 { 0 } else { j.reverse_bits() >> (32 - bity) }).collect();
        let radix2 = bity % 2 == 1;
        let mut otocenia = Vec::new();
        let mut h = if radix2 { 2 } else { 1 };
        while h < n {
            let zaklad = -2.0 * core::f64::consts::PI / (4 * h) as f64;
            for k in 0..h {
                let w = |q: usize| Komplex::jednotkovy(zaklad * (q * k) as f64);
                otocenia.push([w(1), w(2), w(3)]);
            }
            h *= 4;
        }
        PlanFft { n, obrat, radix2, otocenia }
    }

    /// Dĺžka transformácie.
    pub fn dlzka(&self) -> usize {
        self.n
    }

    /// Poloha, na ktorú patrí vstup `j` pred [`PlanFft::fft_z_obrateneho`].
    #[inline]
    pub fn obrat(&self, j: usize) -> usize {
        self.obrat[j] as usize
    }

    /// Dopredná FFT na mieste; vstup `a_j` je už uložený v obrátenom poradí (`x[obrat(j)] = a_j`), výstup
    /// `X[k] = Σ_j a_j·e^(−2πijk/n)` je v prirodzenom poradí. Bez normovania.
    pub fn fft_z_obrateneho(&self, x: &mut [Komplex]) {
        let n = self.n;
        assert_eq!(x.len(), n, "FFT: zlá dĺžka vstupu");
        let mut h = 1;
        if self.radix2 {
            for par in x.chunks_exact_mut(2) {
                let (a, b) = (par[0], par[1]);
                par[0] = a + b;
                par[1] = a - b;
            }
            h = 2;
        }
        let mut t = 0;
        while h < n {
            let otocenia = &self.otocenia[t..t + h];
            for blok in x.chunks_exact_mut(4 * h) {
                let (a, zvysok) = blok.split_at_mut(h);
                let (b, zvysok) = zvysok.split_at_mut(h);
                let (c, d) = zvysok.split_at_mut(h);
                let skupiny = a.iter_mut().zip(b.iter_mut()).zip(c.iter_mut()).zip(d.iter_mut());
                for ((((a, b), c), d), &[w1, w2, w3]) in skupiny.zip(otocenia) {
                    // úseky v obrátenom poradí: a = indexy ≡ 0, b ≡ 2, c ≡ 1, d ≡ 3 (mod 4)
                    let a0 = *a;
                    let b1 = b.nasob(w2);
                    let c1 = c.nasob(w1);
                    let d1 = d.nasob(w3);
                    let t1 = a0 + b1;
                    let t2 = a0 - b1;
                    let t3 = c1 + d1;
                    let t4 = c1 - d1;
                    *a = t1 + t3;
                    *c = t1 - t3;
                    // X[k + h] = t2 − i·t4, X[k + 3h] = t2 + i·t4
                    *b = Komplex { re: t2.re + t4.im, im: t2.im - t4.re };
                    *d = Komplex { re: t2.re - t4.im, im: t2.im + t4.re };
                }
            }
            t += h;
            h *= 4;
        }
    }

    /// Dopredná FFT na mieste so vstupom v prirodzenom poradí (preusporiadanie + [`PlanFft::fft_z_obrateneho`]).
    pub fn fft(&self, x: &mut [Komplex]) {
        assert_eq!(x.len(), self.n, "FFT: zlá dĺžka vstupu");
        for j in 0..self.n {
            let o = self.obrat(j);
            if o > j {
                x.swap(j, o);
            }
        }
        self.fft_z_obrateneho(x);
    }
}
