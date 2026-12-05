//! **Banky QMF pre SBR** – komplexná analýza s 32 pásmami (výstup AAC jadra) a syntéza so 64 pásmami (výstup
//! s dvojnásobnou frekvenciou). Výťah kap. 2 (ES 201 980 obr. 14, okno tab. I.1).
//!
//! Tvar je MPEG **[H]**: analýza berie párne koeficienty okna `c[2n]`, jadro `exp(iπ(k+½)(2n−½)/64)` a mierku 2,
//! syntéza jadro `exp(iπ(k+½)(2n−255)/128)` a mierku 1/64 – celkový zisk 1. DRM (ES obr. 14) berie nepárne
//! koeficienty, iné fázy a žiadnu mierku (zisk 32); obe voľby dávajú takmer dokonalú rekonštrukciu, výstupy sa však
//! líšia o ≈ −43 dB (zmeral pomocník A H21). Voľba okna je preto parameter ([`ParitaOkna`]), kým nerozhodne text
//! MPEG alebo FFmpeg. [!] Obr. 14(a) posúva zásobník len po index 287 – správne je 319 (zásobník má 320 prvkov).
//!
//! **Zmerané (skúšky):** analýza → dolných 32 pásiem syntézy dá vstup prevzorkovaný na dvojnásobok – zisk 0,998–1,002,
//! zvyšok (aliasy, zvlnenie) −72 až −77 dB, oneskorenie 578 výstupných vzoriek (výťah: 577–578).
//!
//! Výpočet je priamy (súčiny s predpočítanými kosínusmi a sínusmi v `f32`); rýchla cesta cez DCT-IV príde, keď
//! bude výsledok overený rozhodcom.

use crate::tabulky::sbr::OKNO_QMF;

/// Pásiem analýzy (nízke pásmo AAC jadra).
pub const PASIEM_ANALYZY: usize = 32;
/// Pásiem syntézy.
pub const PASIEM_SYNTEZY: usize = 64;

/// Ktoré koeficienty okna berie analýza (32 pásiem z okna 640).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParitaOkna {
    /// `c[2n]` – 32-pásmové banky MPEG a 3GPP (Amd 1/Cor 1 obr. 4.44, TS 126 405 obr. 4) **[H]** pre analýzu SBR
    #[default]
    Parne,
    /// `c[2n+1]` – DRM (ES 201 980 obr. 14 a)
    Neparne,
}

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
#[derive(Debug, Clone)]
pub struct AnalyzaQmf {
    /// zásobník 320 vzoriek, najnovšia na indexe 0
    x: Box<[f32; 320]>,
    /// okno pre analýzu (každý druhý koeficient)
    okno: Box<[f32; 320]>,
    /// `2·cos` a `2·sin` jadra: `[k][n]`, k < 32, n < 64
    cos: Box<[[f32; 64]; PASIEM_ANALYZY]>,
    sin: Box<[[f32; 64]; PASIEM_ANALYZY]>,
}

impl AnalyzaQmf {
    pub fn nova(parita: ParitaOkna) -> AnalyzaQmf {
        let posun = match parita {
            ParitaOkna::Parne => 0,
            ParitaOkna::Neparne => 1,
        };
        let mut okno = Box::new([0f32; 320]);
        for (n, o) in okno.iter_mut().enumerate() {
            *o = OKNO_QMF[2 * n + posun] as f32;
        }
        let mut cos = Box::new([[0f32; 64]; PASIEM_ANALYZY]);
        let mut sin = Box::new([[0f32; 64]; PASIEM_ANALYZY]);
        for k in 0..PASIEM_ANALYZY {
            for n in 0..64 {
                let uhol = std::f64::consts::PI * (k as f64 + 0.5) * (2.0 * n as f64 - 0.5) / 64.0;
                cos[k][n] = (2.0 * uhol.cos()) as f32;
                sin[k][n] = (2.0 * uhol.sin()) as f32;
            }
        }
        AnalyzaQmf { x: Box::new([0.0; 320]), okno, cos, sin }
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
        let mut u = [0f32; 64];
        for (n, u) in u.iter_mut().enumerate() {
            let mut s = 0.0;
            for j in 0..5 {
                let i = n + 64 * j;
                s += self.x[i] * self.okno[i];
            }
            *u = s;
        }
        for (k, v) in vystup.iter_mut().enumerate() {
            let (c, s) = (&self.cos[k], &self.sin[k]);
            let (mut re, mut im) = (0.0f32, 0.0f32);
            for n in 0..64 {
                re += u[n] * c[n];
                im += u[n] * s[n];
            }
            *v = Komplex { re, im };
        }
    }
}

/// Syntéza QMF: z 64 komplexných hodnôt podvzorku 64 výstupných vzoriek.
#[derive(Debug, Clone)]
pub struct SyntezaQmf {
    /// zásobník `V` (1280), najnovšie na začiatku
    v: Box<[f32; 1280]>,
    okno: Box<[f32; 640]>,
    /// `cos/64` a `sin/64` jadra: `[n][k]`, n < 128, k < 64
    cos: Box<[[f32; 64]; 128]>,
    sin: Box<[[f32; 64]; 128]>,
}

impl Default for SyntezaQmf {
    fn default() -> Self {
        Self::nova()
    }
}

impl SyntezaQmf {
    pub fn nova() -> SyntezaQmf {
        let mut okno = Box::new([0f32; 640]);
        for (o, c) in okno.iter_mut().zip(OKNO_QMF.iter()) {
            *o = *c as f32;
        }
        let mut cos = Box::new([[0f32; 64]; 128]);
        let mut sin = Box::new([[0f32; 64]; 128]);
        for n in 0..128 {
            for k in 0..64 {
                let uhol = std::f64::consts::PI * (k as f64 + 0.5) * (2.0 * n as f64 - 255.0) / 128.0;
                cos[n][k] = (uhol.cos() / 64.0) as f32;
                sin[n][k] = (uhol.sin() / 64.0) as f32;
            }
        }
        SyntezaQmf { v: Box::new([0.0; 1280]), okno, cos, sin }
    }

    pub fn vynuluj(&mut self) {
        self.v.fill(0.0);
    }

    /// Jeden podvzorok: `vstup[k]`, k < 64 → 64 vzoriek do `vystup`.
    pub fn podvzorok(&mut self, vstup: &[Komplex; PASIEM_SYNTEZY], vystup: &mut [f32]) {
        debug_assert_eq!(vystup.len(), 64);
        self.v.copy_within(0..1152, 128);
        for n in 0..128 {
            let (c, s) = (&self.cos[n], &self.sin[n]);
            let mut a = 0.0f32;
            for k in 0..64 {
                a += vstup[k].re * c[k] - vstup[k].im * s[k];
            }
            self.v[n] = a;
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
    fn rekonstrukcia(parita: ParitaOkna, f: f64) -> (f64, f64) {
        let mut a = AnalyzaQmf::nova(parita);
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

    #[test]
    fn rekonstrukcia_parne_okno_zisk_1() {
        for f in [0.013, 0.07, 0.21, 0.37] {
            let (zisk, zvysok_db) = rekonstrukcia(ParitaOkna::Parne, f);
            // zmerané: zisk 0,9984–1,0017, zvyšok −72 až −77 dB
            assert!((zisk - 1.0).abs() < 0.005, "f {f}: zisk {zisk}");
            assert!(zvysok_db < -70.0, "f {f}: zvyšok {zvysok_db:.1} dB");
        }
    }

    #[test]
    fn rekonstrukcia_neparne_okno() {
        let (zisk, zvysok_db) = rekonstrukcia(ParitaOkna::Neparne, 0.07);
        assert!((zisk - 1.0).abs() < 0.005 && zvysok_db < -70.0, "zisk {zisk}, zvyšok {zvysok_db:.1} dB");
    }

    /// Oneskorenie celej cesty z odozvy na impulz: ťažisko energie aj vrchol ≈ 578 výstupných vzoriek (výťah
    /// kap. 2.3: 577–578); vrchol ≈ 1 a súčet ≈ 2 (impulz prevzorkovaný na dvojnásobok so ziskom 1).
    #[test]
    fn oneskorenie_cesty() {
        for parita in [ParitaOkna::Parne, ParitaOkna::Neparne] {
            let mut a = AnalyzaQmf::nova(parita);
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
            assert!((577.0..579.0).contains(&tazisko), "{parita:?}: ťažisko {tazisko:.2}");
            assert_eq!(vrchol.0 - 640, 578, "{parita:?}");
            assert!((vrchol.1 - 1.0).abs() < 0.01, "{parita:?}: vrchol {}", vrchol.1);
            let sucet: f32 = vystup.iter().sum();
            assert!((sucet - 2.0).abs() < 0.02, "{parita:?}: súčet {sucet}");
        }
    }
}
