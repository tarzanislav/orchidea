//! Prepočet dátumu proleptického gregoriánskeho kalendára (ISO 8601): počet dní od 1. 1. 1970 ↔ (rok, mesiac,
//! deň). Algoritmy „days from civil“ a „civil from days“ – H. Hinnant, *chrono-Compatible Low-Level Date
//! Algorithms* (2013): rok sa posunie tak, aby začínal 1. marca (prestupný deň je na konci roka), a počíta sa po
//! 400-ročných cykloch (146 097 dní) – bez cyklov, bez tabuliek, presne pre každý rok v rozsahu `i64`/dni.
//!
//! Zdroj: zjednotené kópie z 16 súborov (H423); zhodu so starými bit po bite overuje `tests/zhoda_so_starymi.rs`.

/// Dní od 1. 3. 0000 do 1. 1. 1970.
const POSUN_1970: i64 = 719_468;
/// Dní v 400-ročnom cykle gregoriánskeho kalendára.
const DNI_CYKLU: i64 = 146_097;

/// Dni od 1. 1. 1970 → (rok, mesiac 1–12, deň 1–31). Záporné dni sú dátumy pred rokom 1970.
pub const fn datum_z_dni(dni: i64) -> (i64, u32, u32) {
    let z = dni + POSUN_1970;
    let era = z.div_euclid(DNI_CYKLU);
    let doe = z.rem_euclid(DNI_CYKLU); // deň cyklu 0–146 096
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // rok cyklu 0–399
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // deň roka od 1. marca 0–365
    let mp = (5 * doy + 2) / 153; // mesiac od marca 0–11
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// (rok, mesiac 1–12, deň 1–31) → dni od 1. 1. 1970. Deň mimo mesiaca sa počíta ďalej (31. 2. = 3. 3. alebo
/// 2. 3.); mesiac mimo 1–12 nemá zmysel a výsledok preň nie je zaručený.
pub const fn dni_z_datumu(rok: i64, mesiac: u32, den: u32) -> i64 {
    let r = rok - (mesiac <= 2) as i64;
    let era = r.div_euclid(400);
    let yoe = r.rem_euclid(400);
    let mp = ((mesiac + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + den as i64 - 1;
    era * DNI_CYKLU + yoe * 365 + yoe / 4 - yoe / 100 + doy - POSUN_1970
}

/// Prestupný rok gregoriánskeho kalendára (deliteľný 4, storočia len deliteľné 400).
pub const fn je_prestupny(rok: i64) -> bool {
    rok % 4 == 0 && (rok % 100 != 0 || rok % 400 == 0)
}

/// Deň v týždni podľa ISO 8601: 1 = pondelok … 7 = nedeľa (1. 1. 1970 bol štvrtok).
pub const fn den_v_tyzdni(dni: i64) -> u32 {
    ((dni + 3).rem_euclid(7) + 1) as u32
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zname_dni() {
        assert_eq!(datum_z_dni(0), (1970, 1, 1));
        assert_eq!(datum_z_dni(-1), (1969, 12, 31));
        // 19. 1. 2038 – koniec 32-bitového času UNIX (2 147 483 647 s)
        assert_eq!(datum_z_dni(2_147_483_647 / 86_400), (2038, 1, 19));
        assert_eq!(dni_z_datumu(2000, 2, 29), 11_016);
        assert_eq!(datum_z_dni(11_016), (2000, 2, 29));
        // 2100 nie je prestupný: po 28. 2. príde 1. 3.
        assert_eq!(dni_z_datumu(2100, 3, 1) - dni_z_datumu(2100, 2, 28), 1);
        assert_eq!(dni_z_datumu(2000, 3, 1) - dni_z_datumu(2000, 2, 28), 2);
        assert_eq!(datum_z_dni(dni_z_datumu(1600, 1, 1) - 1), (1599, 12, 31));
        assert_eq!(den_v_tyzdni(0), 4);
        assert_eq!(den_v_tyzdni(dni_z_datumu(2026, 12, 25)), 5); // Vianoce 2026 – piatok
        assert!(je_prestupny(2000) && je_prestupny(2024) && !je_prestupny(1900) && !je_prestupny(2100));
    }

    #[test]
    fn tam_a_spat_kazdy_den() {
        let mut ocakavany = (1500, 1, 1);
        for dni in dni_z_datumu(1500, 1, 1)..dni_z_datumu(2500, 1, 1) {
            let d = datum_z_dni(dni);
            assert_eq!(d, ocakavany);
            assert_eq!(dni_z_datumu(d.0, d.1, d.2), dni);
            let dlzka = match d.1 {
                2 if je_prestupny(d.0) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            ocakavany = if d.2 < dlzka {
                (d.0, d.1, d.2 + 1)
            } else if d.1 < 12 {
                (d.0, d.1 + 1, 1)
            } else {
                (d.0 + 1, 1, 1)
            };
        }
    }
}
