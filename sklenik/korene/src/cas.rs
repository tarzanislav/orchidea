//! Miestny čas v Česku a na Slovensku zo sekúnd od 1970 (UTC): SEČ, letný čas SELČ podľa smernice EÚ 2000/84/ES –
//! od poslednej nedele v marci 1:00 UTC do poslednej nedele v októbri 1:00 UTC. Kalendár: gregoriánsky (algoritmy
//! „days from civil“ a „civil from days“, H. Hinnant). Spoločné pre správcu systému aj zberač (R277).

/// Dni od 1. 1. 1970 → (rok, mesiac, deň).
pub fn datum_z_dni(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m, d)
}

/// (rok, mesiac, deň) → dni od 1. 1. 1970.
pub fn dni_z_datumu(r: i32, m: u32, d: u32) -> i64 {
    let r = i64::from(r) - i64::from(m <= 2);
    let era = r.div_euclid(400);
    let yoe = r - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Platí v danom okamihu letný čas (SELČ)?
pub fn letny(unix_s: i64) -> bool {
    let (r, _, _) = datum_z_dni(unix_s.div_euclid(86_400));
    // posledná nedeľa mesiaca (31 dní) o 1:00 UTC; 1. 1. 1970 bol štvrtok
    let posledna_nedela = |m: u32| {
        let d31 = dni_z_datumu(r, m, 31);
        (d31 - (d31 + 4).rem_euclid(7)) * 86_400 + 3600
    };
    unix_s >= posledna_nedela(3) && unix_s < posledna_nedela(10)
}

/// Miestny (rok, mesiac, deň, hodina, minúta).
pub fn miestny(unix_s: i64) -> (i32, u32, u32, u32, u32) {
    let t = unix_s + if letny(unix_s) { 7200 } else { 3600 };
    let (r, m, d) = datum_z_dni(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    (r, m, d, (s / 3600) as u32, (s / 60 % 60) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_selc_a_prechody() {
        // 29. 11. 2026 16:42 SEČ = 15:42 UTC
        assert_eq!(miestny(1_795_966_920), (2026, 11, 29, 16, 42));
        // 2026: letný čas od 29. 3. 1:00 UTC do 25. 10. 1:00 UTC
        let zaciatok = dni_z_datumu(2026, 3, 29) * 86_400 + 3600;
        assert!(!letny(zaciatok - 1) && letny(zaciatok));
        let koniec = dni_z_datumu(2026, 10, 25) * 86_400 + 3600;
        assert!(letny(koniec - 1) && !letny(koniec));
        assert_eq!(miestny(zaciatok), (2026, 3, 29, 3, 0));
        assert_eq!(datum_z_dni(dni_z_datumu(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(miestny(0), (1970, 1, 1, 1, 0));
    }
}
