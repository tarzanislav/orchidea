//! **Syntéza klavíra** (H435, časť 7.1) – aditívna syntéza tuhej struny, vlastný návrh podľa publikácií:
//!
//! - **Frekvencie čiastkových tónov tuhej struny** f_n = n · f₀ · √(1 + B·n²) (H. Fletcher, JASA 36(1), 1964);
//!   koeficient neharmonickosti B rastie od basov k výškam (približne 10⁻⁴ v strede klaviatúry) [H – odhad
//!   z publikovaných meraní, overí sa posluchom].
//! - **Dvojstupňový útlm** (rýchly „okamžitý zvuk“ a pomalý „dozvuk“ – Weinreich, JASA 62(6), 1977): každý čiastkový
//!   tón je súčet dvoch exponenciál; vyššie tóny doznievajú rýchlejšie, basy dlhšie.
//! - **Úder podľa sily** (rýchlosť 1–127): silnejší úder = hlasnejší a jasnejší (viac vyšších čiastkových tónov).
//! - **Tlmič** pri pustení klávesu: útlm s časovou konštantou [`TLMIC_S`].
//! - Oscilátory ako otáčajúci sa fázor (komplexné násobenie, raz za [`NORMALIZACIA`] vzoriek sa dĺžka vráti na 1) –
//!   bez sínusov v slučke, výsledok rovnaký na všetkých strojoch.
//! - **Polyfónia** [`HLASOV`] hlasov (pri plnom počte sa nahradí najtichší pustený, inak najstarší), stereo podľa
//!   výšky (basy vľavo, výšky vpravo – ako pri pohľade na klavír), na konci **obmedzovač** vzorkovej špičky
//!   (strop [`STROP`] ≈ −1 dBFS, nábeh okamžite, uvoľnenie 100 ms) – nikdy orezanie.

use crate::ladenie::Ladenie;
use orchidea_jadro::matematika;

/// Najviac znejúcich hlasov naraz.
pub const HLASOV: usize = 16;
/// Najviac čiastkových tónov hlasu.
pub const NAJVIAC_CIASTKOVYCH: usize = 16;
/// Časová konštanta tlmiča po pustení klávesu (s).
pub const TLMIC_S: f64 = 0.08;
/// Strop výstupu (lineárne, −1 dBFS).
pub const STROP: f32 = 0.891;
/// Po koľkých vzorkách sa fázory vrátia na dĺžku 1.
const NORMALIZACIA: u32 = 256;
/// Hlas pod touto hladinou je doznený (−80 dB).
const DOZNENE: f32 = 1e-4;
/// Nábeh úderu kladivka (s).
const NABEH_S: f64 = 0.002;

/// Jeden čiastkový tón: fázor (re, im), otočenie za vzorku, amplitúdy a útlmy oboch stupňov.
#[derive(Clone, Copy, Debug, Default)]
struct Ciastkovy {
    re: f32,
    im: f32,
    wr: f32,
    wi: f32,
    a1: f32,
    a2: f32,
    k1: f32,
    k2: f32,
}

/// Jeden hlas (jeden stlačený kláves).
#[derive(Clone, Debug)]
struct Hlas {
    nota: u8,
    ciastkove: Vec<Ciastkovy>,
    /// stlačený (false = pustený, tlmič)
    drzany: bool,
    tlmic: f32,
    zisk_tlmica: f32,
    nabeh: f32,
    krok_nabehu: f32,
    vek: u64,
    pan: (f32, f32),
    vzoriek: u32,
}

impl Hlas {
    fn hladina(&self) -> f32 {
        self.zisk_tlmica * self.ciastkove.iter().map(|c| c.a1 + c.a2).sum::<f32>()
    }
}

/// Polyfónny syntetizátor klavíra (stereo, prekladaný výstup).
#[derive(Clone, Debug)]
pub struct Klavir {
    fs: f64,
    ladenie: Ladenie,
    hlasy: Vec<Hlas>,
    vek: u64,
    zisk: f32,
    uvolnenie: f32,
}

/// Koeficient neharmonickosti B pre tón MIDI (rastie k výškam; ≈ 1·10⁻⁴ pri c¹) [H].
pub fn neharmonickost(nota: u8) -> f64 {
    1e-4 * matematika::mocnina(2.0, (nota as f64 - 60.0) / 18.0)
}

/// Frekvencia n-tého čiastkového tónu tuhej struny (Fletcher 1964).
pub fn ciastkovy_ton(f0: f64, n: usize, b: f64) -> f64 {
    n as f64 * f0 * matematika::odmocnina(1.0 + b * (n * n) as f64)
}

impl Klavir {
    pub fn novy(fs: f64, ladenie: Ladenie) -> Klavir {
        Klavir {
            fs,
            ladenie,
            hlasy: Vec::with_capacity(HLASOV),
            vek: 0,
            zisk: 1.0,
            uvolnenie: (1.0 - matematika::exp(-1.0 / (0.1 * fs))) as f32,
        }
    }

    pub fn ladenie(&self) -> Ladenie {
        self.ladenie
    }

    /// Zmena ladenia (platí pre ďalšie údery).
    pub fn nastav_ladenie(&mut self, l: Ladenie) {
        self.ladenie = l;
    }

    /// Počet znejúcich hlasov.
    pub fn znejucich(&self) -> usize {
        self.hlasy.len()
    }

    /// Úder klávesu `nota` (MIDI 21–108) silou `sila` (1–127).
    pub fn stlac(&mut self, nota: u8, sila: u8) {
        let nota = nota.clamp(21, 108);
        let v = sila.clamp(1, 127) as f64 / 127.0;
        // ten istý kláves znova: starý hlas dostane tlmič (struna sa udrie znova)
        for h in self.hlasy.iter_mut().filter(|h| h.nota == nota && h.drzany) {
            h.drzany = false;
        }
        if self.hlasy.len() >= HLASOV {
            // nahradiť najtichší pustený, inak najstarší
            let i = self
                .hlasy
                .iter()
                .enumerate()
                .filter(|(_, h)| !h.drzany)
                .min_by(|a, b| a.1.hladina().total_cmp(&b.1.hladina()))
                .map(|(i, _)| i)
                .unwrap_or_else(|| (0..self.hlasy.len()).min_by_key(|i| self.hlasy[*i].vek).unwrap_or(0));
            self.hlasy.swap_remove(i);
        }
        let f0 = self.ladenie.frekvencia(nota);
        let b = neharmonickost(nota);
        // jas: silnejší úder = pomalší pokles amplitúd čiastkových tónov
        let sklon = 1.6 - 0.8 * v;
        // dozvuk: basy dlhšie (c¹ ≈ 6 s), výšky kratšie
        let dozvuk = 6.0 * matematika::mocnina(2.0, -(nota as f64 - 60.0) / 18.0);
        let hlasitost = 0.65 * v * v.sqrt();
        let mut ciastkove = Vec::with_capacity(NAJVIAC_CIASTKOVYCH);
        let mut suma = 0.0;
        for n in 1..=NAJVIAC_CIASTKOVYCH {
            let f = ciastkovy_ton(f0, n, b);
            if f > 0.45 * self.fs {
                break;
            }
            let a = 1.0 / matematika::mocnina(n as f64, sklon);
            suma += a;
            let tau2 = dozvuk / (1.0 + 0.25 * (n - 1) as f64);
            let tau1 = (tau2 / 8.0).max(0.05);
            let u = 2.0 * std::f64::consts::PI * f / self.fs;
            let k = |tau: f64| matematika::exp(-1.0 / (tau * self.fs)) as f32;
            // fáza čiastkového tónu podľa poradia (deterministická, nie všetky v nule – menšia špička na začiatku)
            let faza = n as f64 * 2.399_963;
            ciastkove.push(Ciastkovy {
                re: matematika::cos(faza) as f32,
                im: matematika::sin(faza) as f32,
                wr: matematika::cos(u) as f32,
                wi: matematika::sin(u) as f32,
                a1: (a * 0.6) as f32,
                a2: (a * 0.4) as f32,
                k1: k(tau1),
                k2: k(tau2),
            });
        }
        let norma = (hlasitost / suma) as f32;
        for c in &mut ciastkove {
            c.a1 *= norma;
            c.a2 *= norma;
        }
        // stereo podľa výšky: konštantný výkon, basy vľavo
        let p = ((nota as f64 - 21.0) / 87.0).clamp(0.0, 1.0) * 0.6 + 0.2;
        let uhol = p * std::f64::consts::FRAC_PI_2;
        self.vek += 1;
        self.hlasy.push(Hlas {
            nota,
            ciastkove,
            drzany: true,
            tlmic: matematika::exp(-1.0 / (TLMIC_S * self.fs)) as f32,
            zisk_tlmica: 1.0,
            nabeh: 0.0,
            krok_nabehu: (1.0 / (NABEH_S * self.fs)) as f32,
            vek: self.vek,
            pan: (matematika::cos(uhol) as f32, matematika::sin(uhol) as f32),
            vzoriek: 0,
        });
    }

    /// Pustenie klávesu `nota` (tlmič).
    pub fn pusti(&mut self, nota: u8) {
        for h in self.hlasy.iter_mut().filter(|h| h.nota == nota) {
            h.drzany = false;
        }
    }

    /// Vygeneruje `ramcov` stereo rámcov a pridá ich do `vystup` (ľ, p, ľ, p …).
    pub fn generuj(&mut self, ramcov: usize, vystup: &mut Vec<f32>) {
        vystup.reserve(ramcov * 2);
        for _ in 0..ramcov {
            let (mut l, mut p) = (0.0f32, 0.0f32);
            for h in &mut self.hlasy {
                let mut s = 0.0f32;
                for c in &mut h.ciastkove {
                    s += (c.a1 + c.a2) * c.im;
                    let re = c.re * c.wr - c.im * c.wi;
                    c.im = c.re * c.wi + c.im * c.wr;
                    c.re = re;
                    c.a1 *= c.k1;
                    c.a2 *= c.k2;
                }
                h.vzoriek += 1;
                if h.vzoriek.is_multiple_of(NORMALIZACIA) {
                    for c in &mut h.ciastkove {
                        let d = (c.re * c.re + c.im * c.im).sqrt();
                        c.re /= d;
                        c.im /= d;
                    }
                }
                if h.nabeh < 1.0 {
                    h.nabeh = (h.nabeh + h.krok_nabehu).min(1.0);
                }
                if !h.drzany {
                    h.zisk_tlmica *= h.tlmic;
                }
                let v = s * h.nabeh * h.zisk_tlmica;
                l += v * h.pan.0;
                p += v * h.pan.1;
            }
            // obmedzovač vzorkovej špičky: nábeh okamžite, uvoľnenie 100 ms
            let spicka = l.abs().max(p.abs());
            let potrebny = if spicka * self.zisk > STROP { STROP / spicka } else { 1.0 };
            self.zisk =
                if potrebny < self.zisk { potrebny } else { self.zisk + (1.0 - self.zisk) * self.uvolnenie };
            let g = self.zisk.min(potrebny);
            vystup.push(l * g);
            vystup.push(p * g);
        }
        // doznené hlasy preč (raz za blok)
        self.hlasy.retain(|h| h.hladina() > DOZNENE || h.nabeh < 1.0);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    /// Najväčší vrchol spektra (Goertzel okolo očakávanej frekvencie s jemným krokom).
    fn najsilnejsia(x: &[f32], od: f64, po: f64, krok: f64) -> f64 {
        let mut naj = (0.0, od);
        let mut f = od;
        while f <= po {
            let w = 2.0 * std::f64::consts::PI * f / FS;
            let (mut s1, mut s2) = (0.0f64, 0.0f64);
            let c = 2.0 * w.cos();
            for (i, v) in x.iter().enumerate() {
                let okno = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / x.len() as f64).cos();
                let s = *v as f64 * okno + c * s1 - s2;
                s2 = s1;
                s1 = s;
            }
            let p = s1 * s1 + s2 * s2 - c * s1 * s2;
            if p > naj.0 {
                naj = (p, f);
            }
            f += krok;
        }
        naj.1
    }

    fn lavy(v: &[f32]) -> Vec<f32> {
        v.iter().step_by(2).copied().collect()
    }

    #[test]
    fn vyska_tonu_pri_440_a_432() {
        for (ladenie, cakane) in [(Ladenie::A440, 440.0), (Ladenie::A432, 432.0)] {
            let mut k = Klavir::novy(FS, ladenie);
            k.stlac(69, 100);
            let mut v = Vec::new();
            k.generuj(48_000, &mut v);
            let f = najsilnejsia(&lavy(&v)[4800..], cakane - 2.0, cakane + 2.0, 0.01);
            // základný tón tuhej struny je o √(1 + B) vyšší (B ≈ 1,4·10⁻⁴ pri a¹ → +0,03 Hz)
            let teoria = cakane * (1.0 + neharmonickost(69)).sqrt();
            assert!((f - teoria).abs() < 0.02, "{ladenie:?}: {f:.3} Hz (teória {teoria:.3})");
        }
    }

    #[test]
    fn neharmonickost_tuhej_struny() {
        let b = neharmonickost(60);
        assert!((b - 1e-4).abs() < 1e-12);
        let f = ciastkovy_ton(261.63, 10, b);
        assert!((f - 10.0 * 261.63 * (1.0f64 + 0.01).sqrt()).abs() < 1e-9);
        assert!(neharmonickost(96) > neharmonickost(60) && neharmonickost(36) < neharmonickost(60));
    }

    #[test]
    fn tlmic_a_doznenie() {
        let mut k = Klavir::novy(FS, Ladenie::A440);
        k.stlac(60, 90);
        let mut v = Vec::new();
        k.generuj(4800, &mut v);
        k.pusti(60);
        v.clear();
        k.generuj(48_000 / 2, &mut v);
        // 0,5 s po pustení (≈ 6 časových konštánt tlmiča) je ticho a hlas zmizol
        let posledne = v[v.len() - 960..].iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(posledne < 1e-3, "{posledne}");
        k.generuj(4800, &mut v);
        assert_eq!(k.znejucich(), 0);
    }

    #[test]
    fn polyfonia_a_obmedzovac() {
        let mut k = Klavir::novy(FS, Ladenie::A440);
        // 20 úderov naplno: najviac 16 hlasov, výstup nikdy nad strop
        for n in 0..20 {
            k.stlac(40 + 2 * n, 127);
        }
        assert_eq!(k.znejucich(), HLASOV);
        let mut v = Vec::new();
        k.generuj(48_000, &mut v);
        let spicka = v.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(spicka <= STROP + 1e-6, "{spicka}");
        assert!(v.iter().all(|x| x.is_finite()));
        // stereo: basy viac vľavo
        let mut k = Klavir::novy(FS, Ladenie::A440);
        k.stlac(30, 100);
        let mut v = Vec::new();
        k.generuj(9600, &mut v);
        let (el, ep): (f32, f32) =
            v.chunks(2).fold((0.0, 0.0), |(a, b), r| (a + r[0] * r[0], b + r[1] * r[1]));
        assert!(el > ep);
    }

    #[test]
    fn rovnaky_vstup_rovnaky_zvuk() {
        let hraj = || {
            let mut k = Klavir::novy(FS, Ladenie::A440);
            let mut v = Vec::new();
            k.stlac(64, 80);
            k.generuj(1000, &mut v);
            k.stlac(67, 70);
            k.generuj(1000, &mut v);
            k.pusti(64);
            k.generuj(1000, &mut v);
            v
        };
        assert_eq!(hraj(), hraj());
    }
}
