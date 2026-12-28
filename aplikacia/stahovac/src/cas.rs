//! **Čas na obrazovku** – dátumy a časy v miestnom čase (posun v minútach od [`crate::system`]), dni archívu,
//! dĺžky a veľkosti po slovensky.

use orchidea_pomocky::datum::{datum_z_dni, den_v_tyzdni};

const DNI_TYZDNA: [&str; 7] = ["pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa"];

/// Deň (číslo dňa od 1970) v miestnom čase.
pub fn den_miestne(t: i64, posun_min: i32) -> i64 {
    (t + i64::from(posun_min) * 60).div_euclid(86_400)
}

/// Začiatok miestneho dňa `den` v sekundách UTC.
pub fn zaciatok_dna(den: i64, posun_min: i32) -> i64 {
    den * 86_400 - i64::from(posun_min) * 60
}

/// `31. 12. 2027`
pub fn datum(t: i64, posun_min: i32) -> String {
    let (r, m, d) = datum_z_dni(den_miestne(t, posun_min));
    format!("{d}. {m}. {r}")
}

/// `20:15`
pub fn hodiny(t: i64, posun_min: i32) -> String {
    let s = (t + i64::from(posun_min) * 60).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s / 60 % 60)
}

/// Meno dňa archívu: `dnes`, `včera`, inak `streda 23. 12.`.
pub fn meno_dna(den: i64, dnes: i64) -> String {
    let (_, m, d) = datum_z_dni(den);
    let tyzden = DNI_TYZDNA[(den_v_tyzdni(den) - 1) as usize];
    match dnes - den {
        0 => format!("dnes ({tyzden} {d}. {m}.)"),
        1 => format!("včera ({tyzden} {d}. {m}.)"),
        _ => format!("{tyzden} {d}. {m}."),
    }
}

/// Dĺžka: `1 h 35 min`, `2 h`, `48 min`, `20 s`.
pub fn dlzka(s: u64) -> String {
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ if (s / 60).is_multiple_of(60) => format!("{} h", s / 3600),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

/// Veľkosť v MB s desatinnou čiarkou: `1234,5 MB`.
pub fn mb(bajtov: u64) -> String {
    let desatiny = (bajtov as f64 / 104_857.6).round() as u64;
    format!("{},{} MB", desatiny / 10, desatiny % 10)
}

/// Rýchlosť z bitov za sekundu: `5,2 MB/s`.
pub fn rychlost(bps: u64) -> String {
    let desatiny = (bps as f64 / 8.0 / 104_857.6).round() as u64;
    format!("{},{} MB/s", desatiny / 10, desatiny % 10)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn casy_a_dni() {
        // 1. 1. 2027 00:30 UTC = 1:30 v pásme +60 min
        let t = orchidea_pomocky::datum::dni_z_datumu(2027, 1, 1) * 86_400 + 1800;
        assert_eq!(hodiny(t, 60), "01:30");
        assert_eq!(datum(t, 60), "1. 1. 2027");
        assert_eq!(datum(t, -60), "31. 12. 2026");
        let dnes = den_miestne(t, 60);
        assert!(meno_dna(dnes, dnes).starts_with("dnes (piatok 1. 1."));
        assert!(meno_dna(dnes - 1, dnes).starts_with("včera (štvrtok 31. 12."));
        assert_eq!(meno_dna(dnes - 2, dnes), "streda 30. 12.");
        assert_eq!(zaciatok_dna(dnes, 60), t - 1800 - 3600);
        assert_eq!(dlzka(95 * 60), "1 h 35 min");
        assert_eq!(dlzka(48 * 60), "48 min");
        assert_eq!(dlzka(2 * 3600), "2 h");
        assert_eq!(mb(1_294_336_000), "1234,4 MB");
        assert_eq!(rychlost(5_452_595 * 8), "5,2 MB/s");
    }
}
