//! **Kalibrácia oneskorenia** (kap. 7.3 návrhu) a **metronóm**. Raz za televízor: hráč ťuká v rytme kliknutí
//! (zvuk) alebo pomaly svietiacej čiarky (obraz, bez blikania – kap. 10); z odchýlok sa vypočíta, o koľko
//! hráč spolu s televízorom a klávesnicou bežne mešká. Hodnotenie v rytme ([`crate::hra::HraVRytme`]) a poloha
//! padajúcich nôt sa o túto hodnotu posunú.
//!
//! Odhad je **medián** odchýlok (odolný voči jednému omylu) po vynechaní prvých úderov (hráč sa chytá rytmu)
//! a úderov ďalej než štvrtina periódy od kliknutia; spoľahlivosť = rozptyl (medián absolútnych odchýlok).

/// Prvé údery, ktoré sa nerátajú.
pub const VYNECHAT: usize = 2;
/// Najmenej platných úderov na výsledok.
pub const NAJMENEJ: usize = 6;
/// Najväčší rozptyl (ms), pri ktorom sa výsledok prijme – inak „skúsme ešte raz“.
pub const NAJVIAC_ROZPTYL_MS: f64 = 40.0;

/// Výsledok kalibrácie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Vysledok {
    /// oneskorenie (ms; kladné = hráč ťuká neskôr) a rozptyl (ms)
    Hotovo { oneskorenie_ms: f64, rozptyl_ms: f64 },
    /// málo úderov – ťukať ďalej
    Malo,
    /// údery príliš nerovnomerné – zopakovať
    Nerovnomerne,
}

/// Kalibrácia: kliknutia v perióde `perioda_ms` od času 0, údery hráča v ms.
#[derive(Clone, Debug)]
pub struct Kalibracia {
    perioda_ms: f64,
    udery: Vec<f64>,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        0.0
    } else if !n.is_multiple_of(2) {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

impl Kalibracia {
    pub fn nova(perioda_ms: f64) -> Kalibracia {
        Kalibracia { perioda_ms: perioda_ms.max(100.0), udery: Vec::new() }
    }

    pub fn uder(&mut self, cas_ms: f64) {
        self.udery.push(cas_ms);
    }

    pub fn vysledok(&self) -> Vysledok {
        let p = self.perioda_ms;
        let mut odchylky: Vec<f64> = self
            .udery
            .iter()
            .skip(VYNECHAT)
            .map(|&t| t - (t / p).round() * p)
            .filter(|d| d.abs() <= p / 4.0)
            .collect();
        if odchylky.len() < NAJMENEJ {
            return Vysledok::Malo;
        }
        let m = median(&mut odchylky);
        let mut abs: Vec<f64> = odchylky.iter().map(|d| (d - m).abs()).collect();
        let rozptyl = median(&mut abs);
        if rozptyl > NAJVIAC_ROZPTYL_MS {
            return Vysledok::Nerovnomerne;
        }
        Vysledok::Hotovo { oneskorenie_ms: m, rozptyl_ms: rozptyl }
    }
}

/// Metronóm: krátke kliknutie (sínus s rýchlym útlmom), prvá doba taktu vyššie a silnejšie. Vlastná syntéza.
#[derive(Clone, Debug)]
pub struct Metronom {
    fs: f64,
    vzoriek_na_dobu: f64,
    dob_v_takte: u32,
    /// poradie vzorky od začiatku
    vzorka: u64,
}

/// Dĺžka kliknutia (s) a frekvencie (Hz): prvá doba, ostatné.
const KLIK_S: f64 = 0.03;
const F_PRVA: f64 = 1_760.0;
const F_DOBA: f64 = 1_320.0;

impl Metronom {
    pub fn novy(fs: f64, tempo: f64, dob_v_takte: u32) -> Metronom {
        Metronom {
            fs,
            vzoriek_na_dobu: fs * 60.0 / tempo.max(20.0),
            dob_v_takte: dob_v_takte.max(1),
            vzorka: 0,
        }
    }

    /// Pridá `ramcov` stereo rámcov kliknutí do `vystup` (sčíta s tým, čo tam je; dĺžku doplní nulami).
    pub fn pridaj(&mut self, ramcov: usize, vystup: &mut Vec<f32>, od: usize) {
        if vystup.len() < od + 2 * ramcov {
            vystup.resize(od + 2 * ramcov, 0.0);
        }
        let klik = (KLIK_S * self.fs) as u64;
        for i in 0..ramcov {
            let n = self.vzorka + i as u64;
            let doba = (n as f64 / self.vzoriek_na_dobu).floor();
            let zaciatok = (doba * self.vzoriek_na_dobu).round() as u64;
            let d = n.saturating_sub(zaciatok);
            if d < klik {
                let prva = (doba as u64).is_multiple_of(u64::from(self.dob_v_takte));
                let (f, a) = if prva { (F_PRVA, 0.35) } else { (F_DOBA, 0.22) };
                let t = d as f64 / self.fs;
                let v = (a * (-t / 0.006).exp() * (2.0 * std::f64::consts::PI * f * t).sin()) as f32;
                vystup[od + 2 * i] += v;
                vystup[od + 2 * i + 1] += v;
            }
        }
        self.vzorka += ramcov as u64;
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kalibracia_najde_oneskorenie() {
        let mut k = Kalibracia::nova(750.0);
        // prvé dva údery mimo, potom 70 ms ± 15 ms a jeden omyl
        for (i, d) in [300.0, -200.0, 70.0, 85.0, 55.0, 72.0, 64.0, 600.0, 78.0, 69.0].iter().enumerate() {
            k.uder(i as f64 * 750.0 + d);
        }
        match k.vysledok() {
            Vysledok::Hotovo { oneskorenie_ms, rozptyl_ms } => {
                assert!((oneskorenie_ms - 70.0).abs() <= 1.0, "{oneskorenie_ms}");
                assert!(rozptyl_ms < 10.0, "{rozptyl_ms}");
            }
            v => panic!("{v:?}"),
        }
        let mut malo = Kalibracia::nova(750.0);
        for i in 0..5 {
            malo.uder(i as f64 * 750.0);
        }
        assert_eq!(malo.vysledok(), Vysledok::Malo);
        let mut zle = Kalibracia::nova(750.0);
        for (i, d) in
            [0.0, 0.0, -150.0, 150.0, -120.0, 130.0, -160.0, 170.0, -100.0, 140.0].iter().enumerate()
        {
            zle.uder(i as f64 * 750.0 + d);
        }
        assert_eq!(zle.vysledok(), Vysledok::Nerovnomerne);
    }

    #[test]
    fn metronom_klika_na_doby() {
        let fs = 48_000.0;
        let mut m = Metronom::novy(fs, 120.0, 4);
        let mut v = Vec::new();
        // po kúskoch – výsledok rovnaký ako naraz
        for i in 0..10 {
            m.pridaj(9_600, &mut v, 2 * 9_600 * i);
        }
        let mut naraz = Vec::new();
        Metronom::novy(fs, 120.0, 4).pridaj(96_000, &mut naraz, 0);
        assert_eq!(v, naraz);
        // kliknutia každých 0,5 s, prvá doba silnejšia
        let energia = |od: usize| -> f32 { v[2 * od..2 * (od + 1_440)].iter().map(|x| x * x).sum() };
        let doby: Vec<f32> = (0..4).map(|d| energia(d * 24_000)).collect();
        assert!(doby[0] > 2.0 * doby[1] && doby[1] > 0.1, "{doby:?}");
        assert!(energia(12_000) < 1e-9, "medzi dobami ticho");
        assert!(v.iter().all(|x| x.abs() <= 0.35));
    }
}
