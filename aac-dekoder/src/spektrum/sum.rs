//! **Náhrada šumom** (PNS, perceptual noise substitution): pásmo s knihou 13 sa namiesto kvantovaného
//! spektra naplní šumom s prenesenou energiou.
//!
//! # Zdroj – US 6,766,293 (náhrada šumom pri kódovaní zvuku)
//! - pásmo šumu označí kniha 13 (NOISE_HCB), na mieste škálovacieho faktora je **miera energie**,
//! - prenáša sa **celková** (nie priemerná) energia nahradených koeficientov s logaritmickým krokom
//!   **1,5 dB** ako škálovací faktor, rozdielovo ako škálovacie faktory (to robí syntax),
//! - dekodér vloží náhodné hodnoty s prenesenou energiou (generátor alebo tabuľka – voľba dekodéra),
//! - ak je pásmo šumom v oboch kanáloch páru, bit M/S volí **rovnaký vektor šumu** v oboch kanáloch
//!   (korelovaný šum) alebo nezávislý šum.
//!
//! # Vzťah energie \[H\] – overiť podľa N2203 / konformančných tokov
//! Pre hodnotu `e` je amplitúda `A = 2^(¼·(e − POSUN_SUMU))` (rovnaká mierka ako zisk škálovacieho
//! faktora) a pásmo jedného okna má energiu **`Σ x² = A² = 2^(½·(e − POSUN_SUMU))`**. Posun
//! [`POSUN_SUMU`] = 90 podľa N2203 a merania proti FFmpeg (pozri konštantu). Pri skupine viacerých krátkych okien sa
//! energia normuje **v každom okne zvlášť** (ako škálovací faktor platí pre každé okno skupiny) – **\[H\]**.
//! Korelovaný šum aj pri `ms_mask_present = 2` – **\[H\]**.
//!
//! # Generátor šumu (vlastný, opakovateľný)
//! Lineárny kongruenčný generátor modulo 2³² `x ← 1664525·x + 1013904223` (Press a kol., Numerical
//! Recipes, 2. vyd., §7.1). Hodnota je `x` ako `i32`, teda rovnomerne v `[−2³¹, 2³¹)`;
//! vektor sa potom znormuje na energiu pásma, takže na rozdelení nezáleží. **Stav je jedno `u32` na kanál**,
//! jeden krok na každý koeficient šumu. Pri korelovanom šume pravý kanál zopakuje kroky ľavého od
//! uloženého stavu a jeho vlastný stav sa neposunie. Ktorý generátor norma predpisuje, nie je dôležité
//! (šum nie je súčasťou konformity bit po bite \[H\]).

use super::{ChybaSpektra, MsMaska, Pasmo, Rozlozenie, mocnina_stvrtiny_f64};
use crate::banka::DLZKA_RAMCA;

/// Posun energie šumu: amplitúda pásma = `2^(¼·(e − POSUN_SUMU))`. **90 podľa N2203** (tft kap. 3.14.3,
/// `noise_nrg = energia − 90`) a **zmerané proti FFmpeg** (4. 12. 2026): energia pásiem šumu ±0,1 dB pri
/// normovaní celkovej energie pásma na `A²` (vzorec v texte `1/(š·√E)` je preklep za `1/√(š·E)`).
pub const POSUN_SUMU: i32 = 90;

/// Násobiteľ generátora šumu (Numerical Recipes, §7.1).
const NASOBITEL: u32 = 1_664_525;
/// Prírastok generátora šumu.
const PRIRASTOK: u32 = 1_013_904_223;

/// Generátor šumu PNS jedného kanála – lineárny kongruenčný modulo 2³², stav jedno `u32`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GeneratorSumu {
    stav: u32,
}

impl Default for GeneratorSumu {
    fn default() -> GeneratorSumu {
        GeneratorSumu::pre_kanal(0)
    }
}

impl GeneratorSumu {
    /// Generátor so stavom `semienko`.
    pub const fn zo_semienka(semienko: u32) -> GeneratorSumu {
        GeneratorSumu { stav: semienko }
    }

    /// Generátor kanála `kanal` (0, 1, …) – každý kanál má iné semienko, aby šum kanálov nebol rovnaký.
    pub const fn pre_kanal(kanal: u32) -> GeneratorSumu {
        GeneratorSumu::zo_semienka(0x1F2E_3D4C ^ kanal.wrapping_mul(0x9E37_79B9))
    }

    /// Súčasný stav.
    pub fn stav(&self) -> u32 {
        self.stav
    }

    /// Ďalšia hodnota v `[−2³¹, 2³¹)`.
    pub fn dalsie(&mut self) -> i32 {
        self.stav = self.stav.wrapping_mul(NASOBITEL).wrapping_add(PRIRASTOK);
        self.stav as i32
    }
}

/// Naplní pásmo jedného okna šumom s energiou `2^(½·(energia − POSUN_SUMU))`.
fn napln(pasmo: &mut [f32], energia: i16, generator: &mut GeneratorSumu) {
    let mut sucet = 0.0f64;
    for x in pasmo.iter_mut() {
        let v = generator.dalsie() as f32 * (1.0 / 2_147_483_648.0);
        *x = v;
        sucet += (v * v) as f64;
    }
    if sucet > 0.0 {
        let mierka = (mocnina_stvrtiny_f64(energia as i32 - POSUN_SUMU) / sucet.sqrt()) as f32;
        for x in pasmo.iter_mut() {
            *x *= mierka;
        }
    }
}

/// PNS jedného kanála (SCE, LFE alebo kanál páru bez korelácie): pásma [`Pasmo::Sum`] sa naplnia šumom.
pub fn dopln_sum(
    spektrum: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma: &[Pasmo],
    generator: &mut GeneratorSumu,
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(pasma.len())?;
    rozlozenie.pre_kazde(|i, rozsah| {
        if let Pasmo::Sum { energia } = pasma[i] {
            napln(&mut spektrum[rozsah], energia, generator);
        }
    });
    Ok(())
}

/// PNS páru kanálov (CPE so spoločným oknom): ak je pásmo šumom v oboch kanáloch a je v ňom M/S,
/// pravý kanál dostane **ten istý vektor šumu** ako ľavý (každý so svojou energiou); inak má každý kanál
/// svoj šum zo svojho generátora.
#[allow(clippy::too_many_arguments)]
pub fn dopln_sum_par(
    lavy: &mut [f32; DLZKA_RAMCA],
    pravy: &mut [f32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma_lave: &[Pasmo],
    pasma_prave: &[Pasmo],
    maska: MsMaska<'_>,
    generator_lavy: &mut GeneratorSumu,
    generator_pravy: &mut GeneratorSumu,
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(pasma_lave.len())?;
    rozlozenie.over_dlzku(pasma_prave.len())?;
    if let MsMaska::Pasma(bity) = maska {
        rozlozenie.over_dlzku(bity.len())?;
    }
    rozlozenie.pre_kazde(|i, rozsah| match (pasma_lave[i], pasma_prave[i]) {
        (Pasmo::Sum { energia: el }, Pasmo::Sum { energia: ep }) if maska.pouzite(i) => {
            let mut spolocny = *generator_lavy;
            napln(&mut lavy[rozsah.clone()], el, generator_lavy);
            napln(&mut pravy[rozsah], ep, &mut spolocny);
        }
        (l, p) => {
            if let Pasmo::Sum { energia } = l {
                napln(&mut lavy[rozsah.clone()], energia, generator_lavy);
            }
            if let Pasmo::Sum { energia } = p {
                napln(&mut pravy[rozsah], energia, generator_pravy);
            }
        }
    });
    Ok(())
}
