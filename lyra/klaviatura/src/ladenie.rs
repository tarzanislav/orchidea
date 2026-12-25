//! **Ladenie** (H435, časť 7.1): rovnomerne temperované ladenie, a¹ (MIDI 69) = 440 Hz alebo 432 Hz (prepínač ako
//! v H433). V syntéze je preladenie presné a bez straty kvality – mení sa len výpočet frekvencie.

use orchidea_jadro::matematika;

/// Ladenie a¹.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ladenie {
    #[default]
    A440,
    A432,
}

impl Ladenie {
    pub fn a_hz(self) -> f64 {
        match self {
            Ladenie::A440 => 440.0,
            Ladenie::A432 => 432.0,
        }
    }

    /// Frekvencia tónu MIDI `nota` (60 = c¹, 69 = a¹).
    pub fn frekvencia(self, nota: u8) -> f64 {
        self.a_hz() * matematika::mocnina(2.0, (nota as f64 - 69.0) / 12.0)
    }
}

/// Meno tónu po slovensky a česky (H namiesto anglického B, B namiesto anglického B♭) s oktávou
/// (helmholtzovsky: c¹ = 60). Krížikom pre čierne klávesy (cis, dis, fis, gis), b pre ais.
pub fn meno_tonu(nota: u8) -> String {
    const MENA: [&str; 12] = ["c", "cis", "d", "dis", "e", "f", "fis", "g", "gis", "a", "b", "h"];
    let oktava = nota as i32 / 12 - 1;
    let m = MENA[(nota % 12) as usize];
    let velke = m[..1].to_uppercase() + &m[1..];
    match oktava {
        4.. => format!("{m}{}", oktava - 3),
        3 => m.to_string(),
        2 => velke,
        o => format!("{velke}{}", 2 - o),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn frekvencie_a_mena() {
        assert!((Ladenie::A440.frekvencia(69) - 440.0).abs() < 1e-9);
        assert!((Ladenie::A432.frekvencia(69) - 432.0).abs() < 1e-9);
        assert!((Ladenie::A440.frekvencia(60) - 261.625_565_300_6).abs() < 1e-6);
        assert!((Ladenie::A440.frekvencia(81) - 880.0).abs() < 1e-9);
        assert_eq!(meno_tonu(60), "c1");
        assert_eq!(meno_tonu(69), "a1");
        assert_eq!(meno_tonu(70), "b1");
        assert_eq!(meno_tonu(71), "h1");
        assert_eq!(meno_tonu(48), "c");
        assert_eq!(meno_tonu(36), "C");
        assert_eq!(meno_tonu(61), "cis1");
        assert_eq!(meno_tonu(72), "c2");
        assert_eq!(meno_tonu(24), "C1");
    }
}
