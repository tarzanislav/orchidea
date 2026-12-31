//! **Spektrum pre vizualizér programu:** [`PASIEM`] hodnôt 0 až 255 od hlbokých tónov po vysoké, [`ZA_SEKUNDU`]-krát za
//! sekundu. Každá má čas v skladbe: zvuk sa dekóduje do pol sekundy vopred a stĺpce sa majú pohnúť, až keď zaznie.
//!
//! Pásma sú rovnomerné v logaritme frekvencie. V hlbokých tónoch sú užšie než krok FFT, tam sa berie hodnota medzi
//! dvoma susednými. Hudba je vo výškach tichšia, preto sa k hladine pridávajú 3 dB na oktávu.

use crate::fft::{Komplex, RealnaFft};
use orchidea_jadro::matematika;

pub const PASIEM: usize = 48;
pub const ZA_SEKUNDU: u32 = 30;

const N: usize = 4096;
const OD_HZ: f64 = 40.0;
const PO_HZ: f64 = 16_000.0;
/// Hladina, ktorá dá 0, a rozsah po 255.
const DNO_DB: f32 = -66.0;
const ROZSAH_DB: f32 = 60.0;
const SKLON_DB: f64 = 3.0;
/// Pokles najviac o toľko medzi dvoma snímkami; stĺpce padajú, nemiznú.
const POKLES: f32 = 14.0;

pub type Stlpce = [u8; PASIEM];

#[derive(Debug, Clone, Copy)]
struct Pasmo {
    od: f32,
    po: f32,
    navyse_db: f32,
}

#[derive(Debug)]
pub struct Spektrum {
    kanaly: usize,
    fs: u32,
    fft: RealnaFft,
    okno: Vec<f32>,
    norma: f32,
    /// zmes kanálov, najviac N − 1 vzoriek a to, čo práve prišlo
    vstup: Vec<f32>,
    /// koľko nových vzoriek chýba do ďalšej snímky
    do_snimky: usize,
    ramec: Vec<f32>,
    spektrum: Vec<Komplex>,
    pasma: [Pasmo; PASIEM],
    hodnoty: [f32; PASIEM],
}

impl Spektrum {
    pub fn nove(kanaly: usize, fs: u32) -> Self {
        let uhol = |n: usize| 2.0 * std::f64::consts::PI * n as f64 / N as f64;
        let okno: Vec<f32> = (0..N).map(|n| (0.5 - 0.5 * matematika::cos(uhol(n))) as f32).collect();
        let kos = |f: f64| (f * N as f64 / f64::from(fs)).min(N as f64 / 2.0) as f32;
        let hranica = |i: usize| OD_HZ * matematika::mocnina(PO_HZ / OD_HZ, i as f64 / PASIEM as f64);
        let pasma = std::array::from_fn(|i| {
            let (a, b) = (hranica(i), hranica(i + 1));
            let oktav = matematika::log2(matematika::odmocnina(a * b) / 1000.0);
            Pasmo { od: kos(a), po: kos(b), navyse_db: (SKLON_DB * oktav) as f32 }
        });
        Self {
            kanaly: kanaly.max(1),
            fs: fs.max(1),
            fft: RealnaFft::nova(N).expect("N je mocnina 2"),
            // sínus s plnou silou má dať 0 dB
            norma: okno.iter().sum::<f32>() / 2.0,
            okno,
            vstup: vec![0.0; N - 1],
            do_snimky: (fs / ZA_SEKUNDU) as usize,
            ramec: vec![0.0; N],
            spektrum: vec![Komplex::NULA; N / 2 + 1],
            pasma,
            hodnoty: [0.0; PASIEM],
        }
    }

    /// Pridá striedavé vzorky, ktorých prvá zaznie v čase `cas_ns`. Každú hotovú snímku dá s časom jej stredu.
    pub fn pridaj(&mut self, striedave: &[f32], cas_ns: i64, mut hotova: impl FnMut(i64, Stlpce)) {
        let k = self.kanaly;
        self.vstup.extend(striedave.chunks_exact(k).map(|r| r.iter().sum::<f32>() / k as f32));
        let nove = striedave.len() / k;
        let mut po = 0;
        while nove - po >= self.do_snimky {
            po += self.do_snimky;
            self.do_snimky = (self.fs / ZA_SEKUNDU).max(1) as usize;
            let stred = po as i64 - N as i64 / 2;
            hotova(cas_ns + stred * 1_000_000_000 / i64::from(self.fs), self.snimka(po));
        }
        self.do_snimky -= nove - po;
        self.vstup.drain(..self.vstup.len() - (N - 1));
    }

    /// Snímka z okna, ktoré končí `po` vzoriek za starým koncom.
    fn snimka(&mut self, po: usize) -> Stlpce {
        let vstup = &self.vstup[po - 1..po - 1 + N];
        for ((r, x), w) in self.ramec.iter_mut().zip(vstup).zip(&self.okno) {
            *r = x * w;
        }
        self.fft.dopredna(&self.ramec, &mut self.spektrum);
        let vykon = |i: usize| self.spektrum.get(i).map_or(0.0, |z| z.vykon());
        let medzi = |x: f32| vykon(x as usize) * (1.0 - x.fract()) + vykon(x as usize + 1) * x.fract();
        for (h, p) in self.hodnoty.iter_mut().zip(&self.pasma) {
            let vnutri = (p.od.ceil() as usize..=p.po as usize).map(vykon);
            let v = vnutri.fold(medzi(p.od).max(medzi(p.po)), f32::max);
            let db = 10.0 * (v / (self.norma * self.norma) + 1e-12).log10() + p.navyse_db;
            let nova = ((db - DNO_DB) / ROZSAH_DB * 255.0).clamp(0.0, 255.0);
            *h = nova.max(*h - POKLES);
        }
        self.hodnoty.map(|h| h as u8)
    }

    /// Posun na iné miesto: nič staré sa neukáže.
    pub fn zabudni(&mut self) {
        *self = Self::nove(self.kanaly, self.fs);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn ton(hz: f64, sila: f32, fs: u32, od: usize, n: usize) -> Vec<f32> {
        (od..od + n)
            .flat_map(|i| {
                let x = sila * (std::f64::consts::TAU * hz * i as f64 / f64::from(fs)).sin() as f32;
                [x, x]
            })
            .collect()
    }

    #[test]
    fn ton_je_v_svojom_stlpci_a_nacas() {
        for (hz, fs) in [(60.0, 44_100), (440.0, 48_000), (5_000.0, 96_000)] {
            let mut s = Spektrum::nove(2, fs);
            let mut v = Vec::new();
            let mut od = 0;
            for n in [1024, 1152, 4608, 7].into_iter().cycle().take(200) {
                let cas = od as i64 * 1_000_000_000 / i64::from(fs);
                s.pridaj(&ton(hz, 0.5, fs, od, n), cas, |t, h| v.push((t, h)));
                od += n;
            }
            let sekund = od as f64 / f64::from(fs);
            assert!((v.len() as f64 - sekund * 30.0).abs() <= 1.0, "{} za {sekund} s", v.len());
            assert!(v.windows(2).all(|w| (w[1].0 - w[0].0 - 33_333_333).abs() < 100_000));
            let koniec = (sekund * 1e9) as i64;
            assert!(v.last().unwrap().0 < koniec && v.last().unwrap().0 > koniec - 200_000_000);
            let naj = (0..PASIEM).max_by_key(|i| v[20].1[*i]).unwrap();
            let ma_byt = (hz / 40.0f64).ln() / 400f64.ln() * PASIEM as f64;
            assert!((naj as f64 - ma_byt).abs() <= 1.5, "{hz} Hz v {naj}, má byť {ma_byt}");
            assert!(v[20].1[(naj + 24) % PASIEM] < v[20].1[naj] / 2, "ostatné sú nízke");
        }
    }

    #[test]
    fn ticho_a_pokles() {
        let mut s = Spektrum::nove(2, 48_000);
        let mut v = Vec::new();
        s.pridaj(&vec![0.0; 48_000], 0, |_, h| v.push(h));
        assert!(v.iter().all(|h| *h == [0; PASIEM]));
        v.clear();
        s.pridaj(&ton(1_000.0, 0.9, 48_000, 0, 24_000), 0, |_, h| v.push(h));
        s.pridaj(&vec![0.0; 96_000], 0, |_, h| v.push(h));
        let naj: Vec<u8> = v.iter().map(|h| *h.iter().max().unwrap()).collect();
        assert!(naj[10] > 200, "{naj:?}");
        assert!(naj.windows(2).all(|w| i32::from(w[0]) - i32::from(w[1]) <= 15) && *naj.last().unwrap() == 0);
    }
}
