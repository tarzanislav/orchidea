//! **Údaje pre okno merača a vizualizér** (kroky L6 a L7 z H433, časti 4.3, 5.3 a 5.4) – bez kreslenia
//! (obrazovku kreslí LÝRA v `orchidea-tv`); tu len analýza zvuku a pravidlá bezpečnosti obrazu.
//!
//! - **Spektrum v 19 pásmach po pol oktáve** (31,5 Hz – 16 kHz, stredy podľa radu IEC 61260) zo súčtu výkonov
//!   kanálov FFT; rýchly nábeh, pokles [`POKLES_DB_S`] dB/s, bodka maxima drží [`DRZANIE_BODKY_S`] s a potom padá
//!   (ako „špičky“ analyzátora vo Winampe – len myšlienka, žiadny kód).
//! - **Krivka zvuku** (osciloskop V2): [`BODOV_VLNY`] bodov z posledného okna.
//! - **Hladiny basov, stredov a výšok** (pre pokojné vizualizácie V3–V5) – vyhladené.
//! - **Počítadlo zábleskov** podľa **ITU-R BT.1702-3**: záblesk = dvojica opačných zmien jasu ≥ 20 cd/m², keď je
//!   tmavší stav pod 160 cd/m²; viac ako 3 záblesky za sekundu na viac ako 25 % plochy je nebezpečné. Vizualizér si
//!   ním skúša každú snímku (a skúšky nad vykreslenými snímkami).

use crate::fft::{Komplex, RealnaFft};
use orchidea_jadro::matematika;

/// Stredy pásiem (Hz), pol oktávy.
pub const STREDY: [f64; 19] = [
    31.5, 45.0, 63.0, 90.0, 125.0, 180.0, 250.0, 355.0, 500.0, 710.0, 1000.0, 1400.0, 2000.0, 2800.0, 4000.0,
    5600.0, 8000.0, 11_200.0, 16_000.0,
];
/// Pokles stĺpcov (dB za sekundu).
pub const POKLES_DB_S: f32 = 20.0;
/// Bodka maxima drží toľko sekúnd, potom padá rýchlosťou [`POKLES_DB_S`].
pub const DRZANIE_BODKY_S: f32 = 1.0;
/// Body krivky zvuku (šírka malej roviny 480 × 270).
pub const BODOV_VLNY: usize = 480;
/// Najnižšia zobrazovaná hladina (dB vzhľadom na plnú stupnicu).
pub const DNO_DB: f32 = -90.0;

const N: usize = 2048;
const DVE_PI: f64 = 2.0 * std::f64::consts::PI;

/// Jedna snímka údajov pre kreslenie.
#[derive(Clone, Debug, PartialEq)]
pub struct Snimka {
    /// hladiny pásiem (dB, [`DNO_DB`] … 0)
    pub pasma_db: [f32; 19],
    /// bodky maxima (dB)
    pub bodky_db: [f32; 19],
    /// krivka zvuku (−1 … 1)
    pub vlna: Vec<f32>,
    /// vyhladené hladiny (0 … 1): basy < 250 Hz, stredy 250 Hz – 4 kHz, výšky > 4 kHz
    pub basy: f32,
    pub stredy: f32,
    pub vysky: f32,
}

/// Analýza zvuku pre okno merača a vizualizér (zmes kanálov).
#[derive(Clone, Debug)]
pub struct AnalyzaZvuku {
    kanaly: usize,
    fs: f64,
    fft: RealnaFft,
    okno: Vec<f32>,
    norma: f32,
    vstup: Vec<f32>,
    ramec: Vec<f32>,
    spektrum: Vec<Komplex>,
    /// rozsahy kanálov FFT pre pásma
    rozsahy: [(usize, usize); 19],
    pasma: [f32; 19],
    bodky: [f32; 19],
    drzanie: [f32; 19],
    hladiny: [f32; 3],
}

impl AnalyzaZvuku {
    pub fn nova(kanaly: usize, fs: f64) -> AnalyzaZvuku {
        let okno: Vec<f32> =
            (0..N).map(|n| (0.5 - 0.5 * matematika::cos(DVE_PI * n as f64 / N as f64)) as f32).collect();
        // súčet výkonov kanálov pásma pre sínus s amplitúdou 1 (Parseval): (Σw / 2)² · ENBW, ENBW = N·Σw²/(Σw)²
        // (pre okno Hann 1,5) – po delení touto normou dá sínus s amplitúdou a hladinu 20·log10(a)
        let sw = okno.iter().map(|w| *w as f64).sum::<f64>();
        let sw2 = okno.iter().map(|w| (*w as f64).powi(2)).sum::<f64>();
        let norma = ((sw / 2.0).powi(2) * N as f64 * sw2 / (sw * sw)).sqrt() as f32;
        let mut rozsahy = [(0, 0); 19];
        for (r, s) in rozsahy.iter_mut().zip(STREDY) {
            let od = (s * matematika::mocnina(2.0, -0.25) * N as f64 / fs).ceil() as usize;
            let po = (s * matematika::mocnina(2.0, 0.25) * N as f64 / fs).floor() as usize;
            let od = od.clamp(1, N / 2);
            *r = (od, po.clamp(od, N / 2));
        }
        AnalyzaZvuku {
            kanaly,
            fs,
            fft: RealnaFft::nova(N).expect("N je mocnina 2"),
            okno,
            norma,
            vstup: Vec::with_capacity(N),
            ramec: vec![0.0; N],
            spektrum: vec![Komplex::NULA; N / 2 + 1],
            rozsahy,
            pasma: [DNO_DB; 19],
            bodky: [DNO_DB; 19],
            drzanie: [0.0; 19],
            hladiny: [0.0; 3],
        }
    }

    /// Pridá prekladané vzorky (uchová sa posledných N vzoriek zmesi).
    pub fn pridaj(&mut self, vstup: &[f32]) {
        let k = self.kanaly;
        for r in vstup.chunks_exact(k) {
            if self.vstup.len() == N {
                self.vstup.remove(0);
            }
            self.vstup.push(r.iter().sum::<f32>() / k as f32);
        }
    }

    /// Snímka po uplynutí `dt` sekúnd od predošlej (nábeh hneď, pokles a bodky podľa času).
    pub fn snimka(&mut self, dt: f32) -> Snimka {
        let n = self.vstup.len();
        for i in 0..N {
            let x = if i + n >= N { self.vstup[i + n - N] } else { 0.0 };
            self.ramec[i] = x * self.okno[i];
        }
        self.fft.dopredna(&self.ramec, &mut self.spektrum);
        let mut hladiny = [0.0f32; 3];
        for (j, &(od, po)) in self.rozsahy.iter().enumerate() {
            let vykon: f32 =
                self.spektrum[od..=po].iter().map(|z| z.vykon()).sum::<f32>() / (self.norma * self.norma);
            let db = if vykon > 0.0 { (10.0 * vykon.log10()).clamp(DNO_DB, 0.0) } else { DNO_DB };
            let pokles = self.pasma[j] - POKLES_DB_S * dt;
            self.pasma[j] = db.max(pokles).max(DNO_DB);
            if self.pasma[j] >= self.bodky[j] {
                (self.bodky[j], self.drzanie[j]) = (self.pasma[j], DRZANIE_BODKY_S);
            } else if self.drzanie[j] > 0.0 {
                self.drzanie[j] -= dt;
            } else {
                self.bodky[j] = (self.bodky[j] - POKLES_DB_S * dt).max(self.pasma[j]);
            }
            let skupina = if STREDY[j] < 250.0 {
                0
            } else if STREDY[j] <= 4000.0 {
                1
            } else {
                2
            };
            hladiny[skupina] = hladiny[skupina].max((self.pasma[j] - DNO_DB) / -DNO_DB);
        }
        // vyhladenie hladín (časová konštanta 0,3 s)
        let a = 1.0 - (-dt / 0.3).exp();
        for (h, n) in self.hladiny.iter_mut().zip(hladiny) {
            *h += (n - *h) * a;
        }
        let vlna = (0..BODOV_VLNY)
            .map(|i| {
                let j = N - BODOV_VLNY * 2 + i * 2;
                if j + n >= N { self.vstup[j + n - N].clamp(-1.0, 1.0) } else { 0.0 }
            })
            .collect();
        Snimka {
            pasma_db: self.pasma,
            bodky_db: self.bodky,
            vlna,
            basy: self.hladiny[0],
            stredy: self.hladiny[1],
            vysky: self.hladiny[2],
        }
    }

    pub fn fs(&self) -> f64 {
        self.fs
    }
}

/// Najviac zábleskov za sekundu (ITU-R BT.1702-3).
pub const NAJVIAC_ZABLESKOV_ZA_S: usize = 3;
/// Zmena jasu, ktorá je záblesk (cd/m²), keď je tmavší stav pod [`TMAVY_POD`].
pub const ZMENA_CD: f32 = 20.0;
pub const TMAVY_POD: f32 = 160.0;

/// Počítadlo zábleskov celej plochy (priemerný jas snímky v cd/m², plocha nad 25 % – volajúci počíta jas
/// tej časti plochy, ktorá sa mení).
#[derive(Clone, Debug)]
pub struct PocitadloZablesku {
    snimok_za_s: usize,
    /// časy (poradie snímok) zmien jasu so smerom
    zmeny: std::collections::VecDeque<(u64, bool)>,
    posledny_extrem: Option<f32>,
    poradie: u64,
}

impl PocitadloZablesku {
    pub fn nove(snimok_za_s: usize) -> PocitadloZablesku {
        PocitadloZablesku {
            snimok_za_s: snimok_za_s.max(1),
            zmeny: Default::default(),
            posledny_extrem: None,
            poradie: 0,
        }
    }

    /// Pridá jas ďalšej snímky; vráti počet zábleskov v poslednej sekunde (záblesk = dve opačné zmeny).
    pub fn pridaj(&mut self, jas_cd: f32) -> usize {
        self.poradie += 1;
        match self.posledny_extrem {
            None => self.posledny_extrem = Some(jas_cd),
            Some(e) => {
                let tmavsi = e.min(jas_cd);
                if (jas_cd - e).abs() >= ZMENA_CD && tmavsi < TMAVY_POD {
                    let nahor = jas_cd > e;
                    if self.zmeny.back().is_none_or(|&(_, s)| s != nahor) {
                        self.zmeny.push_back((self.poradie, nahor));
                    }
                    self.posledny_extrem = Some(jas_cd);
                } else if (jas_cd > e) == self.zmeny.back().is_some_and(|&(_, s)| s) {
                    // pokračuje tým istým smerom – nový extrém
                    self.posledny_extrem = Some(jas_cd);
                }
            }
        }
        while self.zmeny.front().is_some_and(|&(t, _)| t + self.snimok_za_s as u64 <= self.poradie) {
            self.zmeny.pop_front();
        }
        self.zmeny.len() / 2
    }

    /// Je posledná sekunda bezpečná?
    pub fn bezpecne(&self) -> bool {
        self.zmeny.len() / 2 <= NAJVIAC_ZABLESKOV_ZA_S
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    fn sinus(f: f64, a: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (a * matematika::sin(DVE_PI * f * i as f64 / FS)) as f32).collect()
    }

    #[test]
    fn pasma_sinus_1_khz() {
        let mut a = AnalyzaZvuku::nova(1, FS);
        a.pridaj(&sinus(1000.0, 0.5, 4096));
        let s = a.snimka(0.04);
        let i = STREDY.iter().position(|f| *f == 1000.0).unwrap();
        assert!((s.pasma_db[i] - 20.0 * 0.5f32.log10()).abs() < 0.5, "1 kHz {:.2} dB", s.pasma_db[i]);
        for (j, v) in s.pasma_db.iter().enumerate() {
            if j.abs_diff(i) >= 2 {
                assert!(*v < s.pasma_db[i] - 30.0, "pásmo {} Hz: {v:.1} dB", STREDY[j]);
            }
        }
        assert_eq!(s.vlna.len(), BODOV_VLNY);
        assert!(s.vlna.iter().all(|v| v.abs() <= 0.5 + 1e-6));
        assert!(s.stredy > s.basy && s.stredy > s.vysky);
    }

    #[test]
    fn pokles_a_bodky() {
        let mut a = AnalyzaZvuku::nova(1, FS);
        a.pridaj(&sinus(1000.0, 0.5, 4096));
        let i = 10;
        let zac = a.snimka(0.04).pasma_db[i];
        a.pridaj(&vec![0.0; 4096]);
        // po 0,5 s ticha: stĺpec klesol o 10 dB, bodka ešte drží
        let mut s = a.snimka(0.04);
        for _ in 0..12 {
            s = a.snimka(0.04);
        }
        assert!((zac - s.pasma_db[i] - 20.0 * 0.52).abs() < 0.5, "pokles {:.2}", zac - s.pasma_db[i]);
        assert_eq!(s.bodky_db[i], zac, "bodka drží 1 s");
        for _ in 0..25 {
            s = a.snimka(0.04);
        }
        assert!(s.bodky_db[i] < zac && s.bodky_db[i] >= s.pasma_db[i]);
    }

    #[test]
    fn zablesky_podla_bt_1702() {
        // 10 Hz čierna–biela (50 snímok/s): 10 zábleskov za sekundu – nebezpečné
        let mut p = PocitadloZablesku::nove(50);
        let mut naj = 0;
        for i in 0..100 {
            naj = naj.max(p.pridaj(if (i / 5) % 2 == 0 { 5.0 } else { 120.0 }));
        }
        assert!(naj > NAJVIAC_ZABLESKOV_ZA_S && !p.bezpecne(), "{naj}");
        // 1 Hz: bezpečné; pomalé plynulé stmievanie bezpečné
        let mut p = PocitadloZablesku::nove(50);
        for i in 0..200 {
            p.pridaj(if (i / 25) % 2 == 0 { 5.0 } else { 120.0 });
            assert!(p.bezpecne());
        }
        let mut p = PocitadloZablesku::nove(50);
        for i in 0..500 {
            p.pridaj(100.0 - i as f32 * 0.2);
            assert!(p.bezpecne());
        }
        // jasný obraz (tmavší stav nad 160 cd/m²) sa nepočíta
        let mut p = PocitadloZablesku::nove(50);
        for i in 0..100 {
            p.pridaj(if i % 2 == 0 { 200.0 } else { 260.0 });
        }
        assert!(p.bezpecne());
    }
}
