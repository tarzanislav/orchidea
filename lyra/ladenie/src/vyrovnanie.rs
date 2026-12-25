//! **Vyrovnanie hlasitosti** (krok L4 z H433, R5 z H430): cieľ **−18 LUFS** (ako ReplayGain 2 – rozhodnutie
//! vlastníka 25. 12. 15:07), meranie krátkodobej hlasitosti S podľa BS.1770 ([`crate::hlasitost`]).
//!
//! - Zisk sa mení **najviac [`RYCHLOST_DB_S`] dB za sekundu** – stanica ani skladba „nepumpuje“.
//! - **Nahor najviac** po zadanú hranicu a po rezervu skutočnej špičky (zisk + špička posledných 3 s ≤ −1 dBTP);
//!   zvyšok zachytí obmedzovač ([`crate::obmedzovac`]). Nadol bez obmedzenia (najviac −30 dB).
//! - Ticho (S pod −50 LUFS) zisk nemení – medzi skladbami sa nezosilňuje šum.
//! - Zisk sa pamätá na stanicu ([`Vyrovnanie::zisk_db`], [`Vyrovnanie::nastav_zisk_db`]) – pri prepnutí sa začne
//!   od zapamätaného, nie od nuly.

use crate::hlasitost::{MeracHlasitosti, MeracSpicky, db};
use orchidea_jadro::matematika;

/// Cieľová hlasitosť (LUFS).
pub const CIEL_LUFS: f64 = -18.0;
/// Najväčšia zmena zisku za sekundu (dB).
pub const RYCHLOST_DB_S: f64 = 1.0;
/// Pod touto krátkodobou hlasitosťou sa zisk nemení (ticho, šum medzi skladbami).
pub const TICHO_LUFS: f64 = -50.0;
/// Strop skutočnej špičky pre zisk nahor (dBTP).
pub const STROP_DBTP: f64 = -1.0;

/// Vyrovnanie hlasitosti prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct Vyrovnanie {
    kanaly: usize,
    fs: f64,
    najviac_nahor_db: f64,
    merac: MeracHlasitosti,
    /// špičky po 100 ms za posledné 3 s (pred ziskom)
    spicka: MeracSpicky,
    spicky: std::collections::VecDeque<f32>,
    v_bloku: usize,
    spicka_bloku: f32,
    zisk_db: f64,
}

impl Vyrovnanie {
    /// Vyrovnanie na [`CIEL_LUFS`]; zisk nahor najviac `najviac_nahor_db`.
    pub fn nove(kanaly: usize, fs: f64, najviac_nahor_db: f64) -> Vyrovnanie {
        Vyrovnanie {
            kanaly,
            fs,
            najviac_nahor_db: najviac_nahor_db.max(0.0),
            merac: MeracHlasitosti::novy(kanaly, fs),
            spicka: MeracSpicky::novy(kanaly),
            spicky: std::collections::VecDeque::with_capacity(30),
            v_bloku: 0,
            spicka_bloku: 0.0,
            zisk_db: 0.0,
        }
    }

    pub fn zisk_db(&self) -> f64 {
        self.zisk_db
    }

    /// Začať od zapamätaného zisku (stanica, skladba).
    pub fn nastav_zisk_db(&mut self, zisk: f64) {
        self.zisk_db = zisk.clamp(-30.0, self.najviac_nahor_db);
    }

    /// Merač hlasitosti vstupu (pre okno merača).
    pub fn merac(&self) -> &MeracHlasitosti {
        &self.merac
    }

    /// Spracuje vzorky na mieste (zmeria vstup, upraví zisk, vynásobí).
    pub fn spracuj(&mut self, vzorky: &mut [f32]) {
        let blok = ((self.fs / 10.0) as usize).max(1) * self.kanaly;
        for kus in vzorky.chunks_mut(blok) {
            self.merac.pridaj(kus);
            let tp = self.spicka.pridaj(kus);
            self.spicka_bloku = self.spicka_bloku.max(tp);
            self.v_bloku += kus.len();
            if self.v_bloku >= blok {
                if self.spicky.len() == 30 {
                    self.spicky.pop_front();
                }
                self.spicky.push_back(self.spicka_bloku);
                (self.v_bloku, self.spicka_bloku) = (0, 0.0);
            }
            let dt = (kus.len() / self.kanaly) as f64 / self.fs;
            let pred = self.zisk_db;
            if let Some(s) = self.merac.kratkodoba().filter(|s| *s > TICHO_LUFS) {
                let spicka = self.spicky.iter().fold(0.0f32, |a, b| a.max(*b));
                let rezerva = STROP_DBTP - db(spicka);
                // meranie aj špička sú zo vstupu (pred ziskom): zisk nahor najviac po hranicu a po rezervu špičky
                let chceny = (CIEL_LUFS - s).clamp(-30.0, self.najviac_nahor_db.min(rezerva.max(0.0)));
                let krok = RYCHLOST_DB_S * dt;
                self.zisk_db += (chceny - self.zisk_db).clamp(-krok, krok);
            }
            // plynulá zmena zisku cez kus (lineárne v dB → bez skoku)
            let n = (kus.len() / self.kanaly).max(1);
            for (i, ramec) in kus.chunks_exact_mut(self.kanaly).enumerate() {
                let g_db = pred + (self.zisk_db - pred) * (i + 1) as f64 / n as f64;
                let g = matematika::mocnina(10.0, g_db / 20.0) as f32;
                ramec.iter_mut().for_each(|x| *x *= g);
            }
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const FS: f64 = 48_000.0;

    fn stereo_sinus(a_db: f64, s: f64) -> Vec<f32> {
        let a = matematika::mocnina(10.0, a_db / 20.0);
        (0..(s * FS) as usize)
            .flat_map(|i| {
                let v = (a * matematika::sin(2.0 * std::f64::consts::PI * 1000.0 * i as f64 / FS)) as f32;
                [v, v]
            })
            .collect()
    }

    fn vystupna_hlasitost(x: &mut [f32], v: &mut Vyrovnanie, posledne_s: f64) -> f64 {
        v.spracuj(x);
        let od = x.len() - (posledne_s * FS) as usize * 2;
        let mut m = MeracHlasitosti::novy(2, FS);
        m.pridaj(&x[od..]);
        m.integrovana().unwrap()
    }

    #[test]
    fn hlasna_stanica_stisi_na_minus_18() {
        // sínus −10 dBFS stereo = −10 LUFS → po ~ 8 s (1 dB/s) −18 LUFS
        let mut x = stereo_sinus(-10.0, 30.0);
        let mut v = Vyrovnanie::nove(2, FS, 6.0);
        let l = vystupna_hlasitost(&mut x, &mut v, 5.0);
        assert!((l - CIEL_LUFS).abs() <= 0.3, "výstup {l:.2} LUFS, zisk {:.2} dB", v.zisk_db());
    }

    #[test]
    fn ticha_stanica_najviac_po_hranicu_a_rezervu() {
        // −30 LUFS: chcelo by +12 dB, hranica nahor 6 dB → −24 LUFS
        let mut x = stereo_sinus(-30.0, 30.0);
        let mut v = Vyrovnanie::nove(2, FS, 6.0);
        let l = vystupna_hlasitost(&mut x, &mut v, 5.0);
        assert!((l + 24.0).abs() <= 0.3, "výstup {l:.2} LUFS");
        // −20 LUFS, ale špička −2 dBTP (sínus −2 dBFS má S ≈ −2; tu krátky test rezervy): zisk nahor ≤ 1 dB
        let mut x = stereo_sinus(-2.0, 10.0);
        let mut v = Vyrovnanie::nove(2, FS, 6.0);
        v.spracuj(&mut x);
        assert!(v.zisk_db() <= 0.0, "pri hlasnom vstupe len nadol");
    }

    #[test]
    fn zmena_najviac_1_db_za_sekundu_a_ticho() {
        let mut x = stereo_sinus(-6.0, 4.0);
        let mut v = Vyrovnanie::nove(2, FS, 6.0);
        v.spracuj(&mut x);
        // za 4 s najviac −4 dB (meranie S začne po 3 s → menej)
        assert!(v.zisk_db() >= -4.0 - 1e-9 && v.zisk_db() < 0.0, "zisk {:.2}", v.zisk_db());
        let mut ticho = vec![0.0f32; 2 * 48_000 * 5];
        let mut v = Vyrovnanie::nove(2, FS, 6.0);
        v.nastav_zisk_db(3.0);
        v.spracuj(&mut ticho);
        assert_eq!(v.zisk_db(), 3.0, "ticho zisk nemení");
        v.nastav_zisk_db(50.0);
        assert_eq!(v.zisk_db(), 6.0, "zapamätaný zisk najviac po hranicu");
    }
}
