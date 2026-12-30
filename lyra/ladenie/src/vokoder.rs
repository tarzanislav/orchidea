//! **Fázový vokodér so zamknutím fáz** (krok L3 z H433, časť 2.5) – zmena časovej mierky (TSM) bez zmeny výšky;
//! za ním prevzorkovač ([`crate::prevzorkovanie`]) vráti dĺžku a zníži tón. Preladenie 440 → 432 Hz: α = 54/55
//! (výstup kratší o 1,82 %), potom prevzorkovanie 55 : 54.
//!
//! Postup podľa publikácií (všetky staršie ako 20 rokov – časť 2.9):
//! - STFT s oknom Hann N = 4096, krok syntézy Hs = 1024, poloha analýzy p_m = zaokrúhli(m · Hs / α)
//!   (Flanagan a Golden 1966; Portnoff 1976; Dolson 1986);
//! - **spoločná amplitúda a spoločný prírastok fázy** cez všetky zvukové kanály – súčet X_c(m,k) · X_c*(m−1,k)
//!   nezávisí od fázy medzi kanálmi; **jedno otočenie θ(k) pre všetky kanály** → pomer hladín aj rozdiel fáz medzi
//!   kanálmi v každom kanáli FFT ostáva (časť 2.6);
//! - **identita fáz** (Laroche a Dolson, IEEE TSAP 7(3), 1999): vrchol = väčší ako dvaja susedia na každej strane,
//!   oblasť vrcholu po najslabší kanál medzi vrcholmi; celá oblasť dostane otočenie vrcholu;
//! - **prechodový režim**: nový vrchol (o 6 dB silnejší než porovnávacia hodnota predošlého rámca) → oblasť
//!   dostane fázu zo vstupu (θ = 0; Duxbury a kol. 2002, Röbel 2003) a ďalšie [`DRZANIE`] rámce sa jej kanály otáčajú
//!   stredovou frekvenciou kanála – čistý posun v čase, úder ostane na mieste. Nič sa nevystrihuje z časového
//!   priebehu (patent Fraunhofer US 9 230 558 sa nepoužíva).
//!
//! Vlastnosť: pri α = 1 je Δa = Hs, teda θ ≡ 0 a výstup = vstup (po nábehu prvých N − Hs vzoriek).

use crate::fft::{Komplex, RealnaFft};
use orchidea_jadro::matematika;

/// Dĺžka okna.
pub const N: usize = 4096;
/// Krok syntézy (75 % prekrytie).
pub const HS: usize = 1024;
/// Koľko rámcov drží prechodový režim po novom vrchole.
pub const DRZANIE: u8 = 4;
/// Nový vrchol: amplitúda väčšia ako toľkonásobok porovnávacej hodnoty (2 = 6 dB).
const PRAH_NOVEHO: f32 = 2.0;
/// Šírka laloka vrcholu predošlého rámca (± kanály FFT) pre porovnávaciu hodnotu.
const LALOK: usize = 4;
/// Najslabší vrchol (súčet amplitúd FFT okna Hann pre plnú stupnicu ≈ N/2 → −120 dB).
const NAJSLABSI: f32 = 1e-6 * N as f32 / 2.0;

const DVE_PI: f64 = 2.0 * std::f64::consts::PI;

/// Hlavná hodnota uhla v (−π, π].
fn princarg(x: f64) -> f64 {
    x - DVE_PI * (x / DVE_PI).round()
}

/// atan2(y, x) v (−π, π] – vlastný výpočet (rovnaký výsledok na všetkých strojoch): zmenšenie argumentu
/// na |z| ≤ 1, dve polovičné uhly (|t| ≤ tan(π/16)) a Taylorov rad.
pub fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let (ax, ay) = (x.abs(), y.abs());
    let (z, doplnok) = if ay > ax { (ax / ay, true) } else { (ay / ax, false) };
    let mut t = z;
    for _ in 0..2 {
        t /= 1.0 + matematika::odmocnina(1.0 + t * t);
    }
    let t2 = t * t;
    let (mut s, mut clen) = (0.0, t);
    for k in 0..12 {
        let c = clen / (2 * k + 1) as f64;
        s += if k % 2 == 0 { c } else { -c };
        clen *= t2;
    }
    let mut u = 4.0 * s;
    if doplnok {
        u = FRAC_PI_2 - u;
    }
    if x < 0.0 {
        u = PI - u;
    }
    if y < 0.0 { -u } else { u }
}

/// Fázový vokodér prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct Vokoder {
    kanaly: usize,
    alfa: f64,
    okno: Vec<f32>,
    fft: RealnaFft,
    ramec: Vec<f32>,
    spektra: Vec<Vec<Komplex>>,
    predosle: Vec<Vec<Komplex>>,
    a: Vec<f32>,
    a_predosle: Vec<f32>,
    vrcholy: Vec<usize>,
    vrcholy_predosle: Vec<usize>,
    theta: Vec<f64>,
    theta_predosle: Vec<f64>,
    drzanie: Vec<u8>,
    rotacie: Vec<Komplex>,
    pracovne: Vec<Komplex>,
    /// vstupné rámce od `vstup_od` (prekladané)
    vstup: Vec<f32>,
    vstup_od: u64,
    /// poradie ďalšieho rámca analýzy
    m: u64,
    p_predosla: u64,
    /// súčet prekrytých rámcov syntézy od výstupnej vzorky m · Hs (N rámcov × kanály)
    sucet: Vec<f32>,
    vstupnych: u64,
    vystupnych: u64,
}

impl Vokoder {
    /// Vokodér pre `kanaly` kanálov s pomerom časovej mierky `alfa` (výstup / vstup, 0,5–2).
    pub fn novy(kanaly: usize, alfa: f64) -> Vokoder {
        assert!(kanaly >= 1 && (0.5..=2.0).contains(&alfa), "kanály a pomer vokodéra");
        let okno =
            (0..N).map(|n| (0.5 - 0.5 * matematika::cos(DVE_PI * n as f64 / N as f64)) as f32).collect();
        let h = N / 2 + 1;
        Vokoder {
            kanaly,
            alfa,
            okno,
            fft: RealnaFft::nova(N).expect("N je mocnina 2"),
            ramec: vec![0.0; N],
            spektra: vec![vec![Komplex::NULA; h]; kanaly],
            predosle: vec![vec![Komplex::NULA; h]; kanaly],
            a: vec![0.0; h],
            a_predosle: vec![0.0; h],
            vrcholy: Vec::new(),
            vrcholy_predosle: Vec::new(),
            theta: vec![0.0; h],
            theta_predosle: vec![0.0; h],
            drzanie: vec![0; h],
            rotacie: vec![Komplex::NULA; h],
            pracovne: vec![Komplex::NULA; h],
            vstup: Vec::new(),
            vstup_od: 0,
            m: 0,
            p_predosla: 0,
            sucet: vec![0.0; N * kanaly],
            vstupnych: 0,
            vystupnych: 0,
        }
    }

    pub fn alfa(&self) -> f64 {
        self.alfa
    }

    fn poloha(&self, m: u64) -> u64 {
        (m as f64 * HS as f64 / self.alfa).round() as u64
    }

    /// Spracuje prekladané vzorky a hotový výstup pridá do `vystup`.
    pub fn spracuj(&mut self, vstup: &[f32], vystup: &mut Vec<f32>) {
        debug_assert_eq!(vstup.len() % self.kanaly, 0);
        self.vstupnych += (vstup.len() / self.kanaly) as u64;
        self.vstup.extend_from_slice(vstup);
        self.ramce(vystup);
    }

    fn ramce(&mut self, vystup: &mut Vec<f32>) {
        let k = self.kanaly;
        loop {
            let p = self.poloha(self.m);
            let koniec = self.vstup_od + (self.vstup.len() / k) as u64;
            if p + N as u64 > koniec {
                break;
            }
            self.ramec_analyzy(p);
            self.otocenia(p);
            self.syntetizuj(vystup);
            self.p_predosla = p;
            self.m += 1;
            let dalsia = self.poloha(self.m);
            let zahod = (dalsia.saturating_sub(self.vstup_od) as usize).min(self.vstup.len() / k);
            self.vstup.drain(..zahod * k);
            self.vstup_od += zahod as u64;
        }
    }

    fn ramec_analyzy(&mut self, p: u64) {
        let k = self.kanaly;
        let od = (p - self.vstup_od) as usize;
        std::mem::swap(&mut self.spektra, &mut self.predosle);
        std::mem::swap(&mut self.a, &mut self.a_predosle);
        std::mem::swap(&mut self.vrcholy, &mut self.vrcholy_predosle);
        for c in 0..k {
            for n in 0..N {
                self.ramec[n] = self.vstup[(od + n) * k + c] * self.okno[n];
            }
            self.fft.dopredna(&self.ramec, &mut self.spektra[c]);
        }
        let h = N / 2 + 1;
        for i in 0..h {
            let v: f32 = self.spektra.iter().map(|s| s[i].vykon()).sum();
            self.a[i] = v.sqrt();
        }
        self.vrcholy.clear();
        for i in 2..h - 2 {
            let a = self.a[i];
            if a > NAJSLABSI
                && a > self.a[i - 1]
                && a > self.a[i - 2]
                && a >= self.a[i + 1]
                && a >= self.a[i + 2]
            {
                self.vrcholy.push(i);
            }
        }
    }

    /// Otočenia θ(k) pre rámec na polohe `p` (identita fáz, prechodový režim).
    fn otocenia(&mut self, p: u64) {
        let h = N / 2 + 1;
        if self.m == 0 {
            self.theta.iter_mut().for_each(|t| *t = 0.0);
            return;
        }
        let da = (p - self.p_predosla) as f64;
        let posun = da - HS as f64;
        let omega = |i: usize| DVE_PI * i as f64 / N as f64;
        self.theta_predosle.copy_from_slice(&self.theta);
        let theta_pred = &self.theta_predosle;
        // kanály bez vrcholu: otočenie stredovou frekvenciou kanála (čistý posun v čase)
        for (i, (t, tp)) in self.theta.iter_mut().zip(theta_pred.iter()).enumerate() {
            *t = princarg(tp - omega(i) * posun);
        }
        let vrcholy = std::mem::take(&mut self.vrcholy);
        for (j, &v) in vrcholy.iter().enumerate() {
            // oblasť vrcholu: po najslabší kanál medzi susednými vrcholmi
            let od = if j == 0 { 0 } else { najslabsi(&self.a, vrcholy[j - 1], v) + 1 };
            let po = if j + 1 == vrcholy.len() { h - 1 } else { najslabsi(&self.a, v, vrcholy[j + 1]) };
            // porovnávacia hodnota: vrchol predošlého rámca v laloku, inak vlastný kanál predošlého rámca
            let blizky = self.vrcholy_predosle.iter().find(|&&q| q.abs_diff(v) <= LALOK);
            let porovnaj = blizky.map_or(self.a_predosle[v], |&q| self.a_predosle[q]);
            if self.a[v] > PRAH_NOVEHO * porovnaj {
                // nový vrchol (úder, nástup tónu): fáza zo vstupu a držanie prechodového režimu
                for i in od..=po {
                    self.theta[i] = 0.0;
                    // + 1: na konci tohto rámca sa odpočíta – drží ďalšie DRZANIE rámce
                    self.drzanie[i] = DRZANIE + 1;
                }
                continue;
            }
            if self.drzanie[v] > 0 {
                // drží prechodový režim – otočenie stredovou frekvenciou kanála (už nastavené vyššie)
                continue;
            }
            // ustálený vrchol: okamžitá frekvencia z prírastku fázy cez všetky kanály
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for c in 0..self.kanaly {
                let z = self.spektra[c][v].nasob(self.predosle[c][v].zdruzeny());
                re += z.re as f64;
                im += z.im as f64;
            }
            let dphi = atan2(im, re);
            let w = omega(v) + princarg(dphi - omega(v) * da) / da;
            let t = princarg(theta_pred[v] - w * posun);
            for i in od..=po {
                if self.drzanie[i] == 0 {
                    self.theta[i] = t;
                }
            }
        }
        self.vrcholy = vrcholy;
        for d in self.drzanie.iter_mut() {
            *d = d.saturating_sub(1);
        }
    }

    fn syntetizuj(&mut self, vystup: &mut Vec<f32>) {
        let k = self.kanaly;
        let h = N / 2 + 1;
        // e^(jθ) raz na kanál FFT, pre všetky zvukové kanály rovnako
        for i in 0..h {
            self.rotacie[i] = Komplex::jednotkovy(self.theta[i]);
        }
        let mierka = 1.0 / (N as f32 * 1.5);
        for c in 0..k {
            for i in 0..h {
                self.pracovne[i] = self.spektra[c][i].nasob(self.rotacie[i]);
            }
            self.fft.spatna(&self.pracovne, &mut self.ramec);
            for n in 0..N {
                self.sucet[n * k + c] += self.ramec[n] * self.okno[n] * mierka;
            }
        }
        vystup.extend_from_slice(&self.sucet[..HS * k]);
        self.vystupnych += HS as u64;
        self.sucet.drain(..HS * k);
        self.sucet.extend(std::iter::repeat_n(0.0, HS * k));
    }

    /// Koniec prúdu: dorobí rámce nad poslednými vzorkami (doplní nuly) a výstup skráti na ⌊vstup · α⌉ vzoriek.
    pub fn dokonci(&mut self, vystup: &mut Vec<f32>) {
        let ciel = (self.vstupnych as f64 * self.alfa).round() as u64;
        let mut docasny = Vec::new();
        while self.vystupnych < ciel {
            self.vstup.extend(std::iter::repeat_n(0.0, HS * self.kanaly));
            self.ramce(&mut docasny);
        }
        let navyse = (self.vystupnych - ciel) as usize * self.kanaly;
        docasny.truncate(docasny.len() - navyse.min(docasny.len()));
        vystup.extend_from_slice(&docasny);
    }
}

/// Kanál s najmenšou amplitúdou medzi vrcholmi `od` a `po` (bez nich).
fn najslabsi(a: &[f32], od: usize, po: usize) -> usize {
    let mut naj = od + 1;
    for i in od + 1..po {
        if a[i] < a[naj] {
            naj = i;
        }
    }
    naj.min(po.saturating_sub(1)).max(od)
}
