//! **Veľký výkyv hlasitosti filmu:** kedy film potrebuje vyrovnanie ([`crate::film`]) a kedy ho nechať tak.
//!
//! Nič sa neskenuje vopred – posudzuje sa zvuk, ktorý sa práve prehráva, desaťkrát za sekundu. Merajú sa hodnoty
//! z ITU-R BS.1770 a EBU Tech 3341 (hlasitosť za 3 s a za 0,4 s), porovnanie tichej reči s hlasnými miestami má
//! vzor v rozsahu hlasitosti EBU Tech 3342; prahy sú naše.
//!
//! - **Základ** = obvyklá hlasitosť reči: medián trojsekundovej hlasitosti za posledné [`OKNO_S`] s bez ticha
//!   ([`TICHO_LUFS`]); najmenej [`ZAKLAD_OD_S`] s zvuku. Dlhá hudba základ zdvihne, preto ju nič neoznačí.
//! - **Veľký výkyv** = zvuk o [`VELKY_LU`] LU nad základom a zároveň naozaj hlasný ([`VELKY_LUFS`]), aspoň pol sekundy
//!   z poslednej sekundy. Jediné klepnutie alebo buchnutie dverí je kratšie. Stačí jeden.
//! - **Menší výkyv** ([`MENSI_LU`], [`MENSI_LUFS`]) musí do [`MENSI_NAJVIAC_S`] s skončiť návratom k reči – tým sa líši
//!   od hudby titulkov, ktorá hrá dlhšie. Treba ich [`MENSICH`] za [`MENSIE_ZA_S`] s.

use crate::hlasitost::MeracHlasitosti;
use std::collections::VecDeque;

/// Krok posudzovania za sekundu (podblok merača má 100 ms).
pub const KROKOV_ZA_S: u32 = 10;
/// Základ sa počíta z takto dlhého úseku.
pub const OKNO_S: usize = 120;
/// Najmenej sekúnd zvuku, kým sa niečo posúdi.
pub const ZAKLAD_OD_S: usize = 10;
/// Tichšie miesta sa do základu nerátajú.
pub const TICHO_LUFS: f64 = -45.0;
/// Základ nie je nikdy nižší – po tichom lese by inak bola „výbuchom“ aj obyčajná reč.
pub const ZAKLAD_NAJMENEJ_LUFS: f64 = -32.0;
pub const VELKY_LU: f64 = 15.0;
pub const VELKY_LUFS: f64 = -15.0;
pub const MENSI_LU: f64 = 10.0;
pub const MENSI_LUFS: f64 = -20.0;
pub const MENSI_NAJVIAC_S: u32 = 15;
pub const MENSICH: usize = 3;
pub const MENSIE_ZA_S: u64 = 600;
/// Návrat k reči: najviac toľko nad základom, celú sekundu.
const NAVRAT_LU: f64 = 5.0;
/// Hlasných podblokov z posledných desiatich.
const HLASNYCH: u32 = 5;

/// Menší výkyv, ktorý ešte trvá.
#[derive(Clone, Copy, Debug)]
struct Mensi {
    zaklad: f64,
    krokov: u32,
    /// krokov po sebe, v ktorých je hlasitosť zase pri reči
    pri_reci: u32,
}

/// Posudzovanie jedného filmu.
#[derive(Clone, Debug, Default)]
pub struct Vykyv {
    /// trojsekundová hlasitosť raz za sekundu
    okno: VecDeque<f64>,
    zaklad: Option<f64>,
    krok: u64,
    /// posledných desať podblokov nad prahom (bity): veľký a menší výkyv
    velke: u32,
    mensie: u32,
    mensi: Option<Mensi>,
    /// kroky, v ktorých menšie výkyvy skončili
    skoncene: VecDeque<u64>,
}

/// Prah nad základom, nie však tichší než `najmenej`.
fn prah(zaklad: f64, nad: f64, najmenej: f64) -> f64 {
    (zaklad + nad).max(najmenej)
}

impl Vykyv {
    /// Obvyklá hlasitosť reči (LUFS); `None`, kým nie je z čoho.
    pub fn zaklad(&self) -> Option<f64> {
        self.zaklad
    }

    /// Posun vo filme: čo sa práve dialo, neplatí; základ je z toho istého filmu, ostáva.
    pub fn prerusenie(&mut self) {
        (self.velke, self.mensie, self.mensi) = (0, 0, None);
    }

    /// Volá sa raz za 100 ms zvuku. `true` = film vyrovnanie potrebuje.
    pub fn posud(&mut self, m: &MeracHlasitosti) -> bool {
        self.krok += 1;
        if self.krok.is_multiple_of(u64::from(KROKOV_ZA_S)) {
            self.dopln_zaklad(m.kratkodoba());
        }
        let (Some(zaklad), Some(podblok), Some(okamzita)) = (self.zaklad, m.najnovsia(), m.okamzita()) else {
            return false;
        };
        let velky = prah(zaklad, VELKY_LU, VELKY_LUFS);
        let mensi = prah(zaklad, MENSI_LU, MENSI_LUFS);
        let posun = |bity: u32, nad: bool| (bity << 1 | u32::from(nad)) & 0x3ff;
        self.velke = posun(self.velke, podblok >= velky);
        self.mensie = posun(self.mensie, podblok >= mensi);
        if self.velke.count_ones() >= HLASNYCH && okamzita >= velky {
            return true;
        }
        self.krok_mensieho(zaklad, okamzita, okamzita >= mensi)
    }

    fn dopln_zaklad(&mut self, kratkodoba: Option<f64>) {
        let Some(s) = kratkodoba.filter(|s| *s > TICHO_LUFS) else { return };
        if self.okno.len() == OKNO_S {
            self.okno.pop_front();
        }
        self.okno.push_back(s);
        if self.okno.len() >= ZAKLAD_OD_S {
            let mut v: Vec<f64> = self.okno.iter().copied().collect();
            v.sort_by(f64::total_cmp);
            self.zaklad = Some(v[v.len() / 2].max(ZAKLAD_NAJMENEJ_LUFS));
        }
    }

    fn krok_mensieho(&mut self, zaklad: f64, okamzita: f64, nad: bool) -> bool {
        let Some(v) = &mut self.mensi else {
            if nad && self.mensie.count_ones() >= HLASNYCH {
                self.mensi = Some(Mensi { zaklad, krokov: 0, pri_reci: 0 });
            }
            return false;
        };
        v.krokov += 1;
        v.pri_reci = if okamzita <= v.zaklad + NAVRAT_LU { v.pri_reci + 1 } else { 0 };
        if v.pri_reci < KROKOV_ZA_S {
            // dlhá hudba: čakať na návrat nemá zmysel, základ sa jej medzitým prispôsobí
            if v.krokov > 4 * MENSI_NAJVIAC_S * KROKOV_ZA_S {
                self.mensi = None;
            }
            return false;
        }
        let kratky = v.krokov <= MENSI_NAJVIAC_S * KROKOV_ZA_S;
        self.mensi = None;
        if kratky {
            self.skoncene.push_back(self.krok);
        }
        let od = self.krok.saturating_sub(MENSIE_ZA_S * u64::from(KROKOV_ZA_S));
        self.skoncene.retain(|k| *k >= od);
        self.skoncene.len() >= MENSICH
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    pub const FS: u32 = 48_000;

    /// Šum v stereu, ktorý má po úsekoch `(LUFS, sekúnd)` zadanú hlasitosť; `rec` ho člení ako slabiky.
    pub fn zvuk(useky: &[(f64, f64)], rec: bool) -> Vec<f32> {
        let mut x = 0x1234_5678_u32;
        let mut von = Vec::new();
        for &(lufs, sekund) in useky {
            let mut v: Vec<f32> = (0..(sekund * f64::from(FS)) as usize)
                .flat_map(|i| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let s = (x >> 8) as f32 / (1 << 23) as f32 - 1.0;
                    let t = i as f64 / f64::from(FS);
                    // slabiky štyrikrát za sekundu a pauza na konci každej tretej sekundy
                    let obalka = match rec {
                        true if t % 3.0 > 2.6 => 0.03,
                        true => 0.35 + 0.65 * (std::f64::consts::PI * 4.0 * t).sin().abs(),
                        false => 1.0,
                    };
                    [s * obalka as f32; 2]
                })
                .collect();
            let mut m = MeracHlasitosti::novy(2, f64::from(FS));
            m.pridaj(&v);
            if let Some(l) = m.integrovana() {
                let g = crate::film::nasobok(lufs - l);
                v.iter_mut().for_each(|s| *s *= g);
            }
            von.extend(v);
        }
        von
    }

    /// Sekunda, v ktorej sa výkyv našiel.
    fn najdi(v: &[f32]) -> Option<f64> {
        let (mut m, mut vykyv) = (MeracHlasitosti::novy(2, f64::from(FS)), Vykyv::default());
        v.chunks(FS as usize / 10 * 2).enumerate().find_map(|(i, kus)| {
            m.pridaj(kus);
            vykyv.posud(&m).then_some((i + 1) as f64 / 10.0)
        })
    }

    #[test]
    fn vybuch_po_tichej_reci() {
        for vybuch in [-8.0, -12.0] {
            let film = [zvuk(&[(-29.0, 30.0)], true), zvuk(&[(vybuch, 3.0)], false)].concat();
            let t = najdi(&film).expect("výbuch sa nájde");
            println!("výbuch {vybuch} LUFS: po {:.1} s", t - 30.0);
            assert!((30.4..31.0).contains(&t), "{t}");
        }
    }

    #[test]
    fn klepnutie_nestaci() {
        for (lufs, dlzka) in [(-3.0, 0.05), (-6.0, 0.3)] {
            let film =
                [zvuk(&[(-29.0, 20.0)], true), zvuk(&[(lufs, dlzka)], false), zvuk(&[(-29.0, 20.0)], true)];
            assert_eq!(najdi(&film.concat()), None, "{lufs} LUFS {dlzka} s");
        }
    }

    #[test]
    fn vyrovnany_serial_a_hudba() {
        // reč −24 ± 3, hudba medzi scénami, tichý začiatok
        let serial = [
            zvuk(&[(-50.0, 5.0), (-38.0, 15.0)], false),
            zvuk(&[(-24.0, 40.0), (-27.0, 20.0), (-21.0, 20.0)], true),
            zvuk(&[(-18.0, 20.0)], false),
            zvuk(&[(-24.0, 30.0), (-20.0, 10.0), (-26.0, 20.0)], true),
        ]
        .concat();
        assert_eq!(najdi(&serial), None, "seriál");
        // sloha, refrén, medzihra, koniec skladby a ďalšia
        let hudba = zvuk(
            &[(-16.0, 20.0), (-9.0, 20.0), (-20.0, 6.0), (-9.0, 20.0), (-55.0, 2.0), (-12.0, 30.0)],
            false,
        );
        assert_eq!(najdi(&hudba), None, "hudba");
    }

    /// Hudba titulkov po tichej úvodnej scéne aj na začiatku filmu.
    #[test]
    fn hudba_titulkov() {
        let film = [
            zvuk(&[(-29.0, 60.0)], true),
            zvuk(&[(-16.0, 50.0)], false),
            zvuk(&[(-29.0, 40.0)], true),
            zvuk(&[(-17.0, 30.0)], false),
            zvuk(&[(-29.0, 40.0)], true),
        ];
        assert_eq!(najdi(&film.concat()), None);
        let film = [zvuk(&[(-15.0, 40.0)], false), zvuk(&[(-28.0, 60.0)], true)];
        assert_eq!(najdi(&film.concat()), None);
    }

    /// Opakované menšie výkyvy (krik, streľba) film prezradia až tretím.
    #[test]
    fn mensie_vykyvy() {
        let scena = [zvuk(&[(-29.0, 25.0)], true), zvuk(&[(-16.5, 4.0)], false)].concat();
        assert_eq!(
            najdi(&[&scena[..], &scena, &zvuk(&[(-29.0, 20.0)], true)].concat()),
            None,
            "dva nestačia"
        );
        let t = najdi(&[&scena[..], &scena, &scena, &zvuk(&[(-29.0, 20.0)], true)].concat());
        assert!(t.is_some_and(|t| (87.0..92.0).contains(&t)), "{t:?}");
    }

    #[test]
    fn posun_necha_zaklad() {
        let (mut m, mut v) = (MeracHlasitosti::novy(2, f64::from(FS)), Vykyv::default());
        for kus in zvuk(&[(-29.0, 20.0)], true).chunks(FS as usize / 10 * 2) {
            m.pridaj(kus);
            assert!(!v.posud(&m));
        }
        let pred = v.zaklad().expect("základ");
        assert!((pred + 29.0).abs() < 1.5, "{pred}");
        m.zabudni_okno();
        v.prerusenie();
        assert_eq!(v.zaklad(), Some(pred));
        let hlasny = zvuk(&[(-8.0, 2.0)], false);
        assert!(hlasny.chunks(FS as usize / 10 * 2).any(|kus| {
            m.pridaj(kus);
            v.posud(&m)
        }));
    }
}
