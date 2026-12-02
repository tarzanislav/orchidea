//! **Inverzná kvantizácia** a škálovacie faktory: `x = sgn(q)·|q|^(4/3)·2^(¼·(sf − 100))`.
//!
//! - **T403 §5.6.2** (kodér): kvantovanie `q = sgn(x)·⌊(|x|/2^(g/4))^(3/4) + 0,4054⌋` a inverzné
//!   kvantovanie `x = sgn(q)·|q|^(4/3)·2^(g/4)`, kde `g` je zisk pásma z `globalGain` a `scf` (znamienko
//!   rozdielu je v PDF zle čitateľné; hodnotu `sf` pásma dáva syntax).
//! - **Krok 1,5 dB** (ITU-R BS.1196): `20·log10(2^(1/4)) = 1,505 dB` na jednotku škálovacieho faktora.
//! - **Posun 100** ([`POSUN_SF`], SF_OFFSET) medzi hodnotou škálovacieho faktora z toku a ziskom `g`
//!   voľné zdroje neuvádzajú (T403 počíta len s rozdielom `globalGain − scf`) – **\[H\]**: overiť podľa
//!   N2203 / konformančných tokov. Pri `sf = 100` je zisk 1.
//! - **Hranica 8191** ([`MAX_KVANT`], 13 bitov escape v knihe 11) – **\[H\]**: overiť podľa N2203.
//!
//! Tabuľka `|q|^(4/3)` pre `|q| ≤ 8191` sa vypočíta raz pri prvom použití: v `f64` (`q·∛q`, tretia
//! odmocnina z deterministickej mocniny jadra spresnená jedným krokom Newtonovej metódy) a raz zaokrúhli
//! na `f32` – relatívna chyba ≤ 2⁻²⁴ (½ ulp `f32`); pre celé tretie mocniny (`m³ ≤ 8191`) je výsledok
//! presne `m⁴`. Pre 16- až 24-bitový výstup to stačí; zvyšok dekodéra počíta tiež v `f32`.

use super::{ChybaSpektra, Pasmo, Rozlozenie, mocnina_stvrtiny};
use crate::banka::DLZKA_RAMCA;
use orchidea_jadro::matematika;
use std::sync::OnceLock;

/// Najväčšia absolútna kvantovaná hodnota (escape v knihe 11 má najviac 13 bitov) \[H\].
pub const MAX_KVANT: i32 = 8191;
/// Posun škálovacieho faktora (SF_OFFSET): zisk pásma = `2^(¼·(sf − POSUN_SF))` \[H\].
pub const POSUN_SF: i32 = 100;

/// `|q|^(4/3)` v `f64` – `q·∛q`, ∛q z `exp(ln q / 3)` spresnená krokom Newtonovej metódy.
pub fn mocnina_4_3_f64(q: u32) -> f64 {
    if q == 0 {
        return 0.0;
    }
    let x = q as f64;
    let t = matematika::mocnina(x, 1.0 / 3.0);
    let t = t - (t * t * t - x) / (3.0 * t * t);
    x * t
}

fn tabulka() -> &'static [f32] {
    static TABULKA: OnceLock<Vec<f32>> = OnceLock::new();
    TABULKA.get_or_init(|| (0..=MAX_KVANT as u32).map(|q| mocnina_4_3_f64(q) as f32).collect())
}

/// `sgn(q)·|q|^(4/3)` z tabuľky; `None`, ak `|q| > 8191`.
pub fn mocnina_4_3(q: i32) -> Option<f32> {
    let v = *tabulka().get(q.unsigned_abs() as usize)?;
    Some(if q < 0 { -v } else { v })
}

/// Zisk pásma so škálovacím faktorom `sf`: `2^(¼·(sf − 100))` [H posun].
pub fn zisk(sf: i32) -> f32 {
    mocnina_stvrtiny(sf - POSUN_SF)
}

/// Inverzná kvantizácia jedného kanála: `kvanty` (po oknách, ako `spektrum`) → `spektrum`.
///
/// `pasma[g · max_sfb + sfb]` udáva druh pásma; pásma [`Pasmo::Normalne`] sa vynásobia ziskom, všetky
/// ostatné (nulové, šum, intenzita) a koeficienty nad `max_sfb` sú 0 – šum a intenzitu doplnia
/// [`dopln_sum`](super::dopln_sum) a [`stereo`](super::stereo()). Chyba pri `|q| > 8191`.
pub fn inverzne_kvantuj(
    kvanty: &[i32; DLZKA_RAMCA],
    rozlozenie: &Rozlozenie<'_>,
    pasma: &[Pasmo],
    spektrum: &mut [f32; DLZKA_RAMCA],
) -> Result<(), ChybaSpektra> {
    rozlozenie.over_dlzku(pasma.len())?;
    let t = tabulka();
    spektrum.fill(0.0);
    let mut vysledok = Ok(());
    rozlozenie.pre_kazde(|i, rozsah| {
        let Pasmo::Normalne { sf } = pasma[i] else { return };
        if vysledok.is_err() {
            return;
        }
        let g = zisk(sf as i32);
        for (x, &q) in spektrum[rozsah.clone()].iter_mut().zip(&kvanty[rozsah.clone()]) {
            let Some(&v) = t.get(q.unsigned_abs() as usize) else {
                vysledok = Err(ChybaSpektra::VelkyKvant(q));
                return;
            };
            let v = v * g;
            *x = if q < 0 { -v } else { v };
        }
    });
    vysledok
}
