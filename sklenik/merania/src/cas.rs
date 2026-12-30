//! Čas zberača: stredoeurópsky (SEČ, letný SELČ) zo sekúnd od 1970 – rovnaký na serveri aj na PC, aby sa denníky
//! zhodovali.

/// Čas pre mená priečinkov a prehľad (rok, mesiac, deň, hodina, minúta, sekunda).
pub type Cas = (i32, u32, u32, u32, u32, u32);

pub fn unix_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Posun stredoeurópskeho času voči UTC (s): SEČ +1 h, letný čas SELČ +2 h od poslednej nedele v marci 1:00 UTC do
/// poslednej nedele v októbri 1:00 UTC (smernica 2000/84/ES). Hodiny pred nastavením zo siete (rok 1970) bez posunu.
pub fn stredoeuropsky_posun_s(s: u64) -> u64 {
    let (r, ..) = z_unix(s);
    if r < 2000 {
        return 0;
    }
    // posledná nedeľa mesiaca m (31 dní) o 1:00 UTC v sekundách od 1970
    let posledna_nedela = |m: u32| -> u64 {
        let d31 = dni_od_1970(r, m, 31);
        let den_tyzdna = (d31 + 4).rem_euclid(7); // 1. 1. 1970 bol štvrtok (4), nedeľa = 0
        ((d31 - den_tyzdna) * 86_400 + 3600) as u64
    };
    if s >= posledna_nedela(3) && s < posledna_nedela(10) { 7200 } else { 3600 }
}

/// Počet dní od 1. 1. 1970 (algoritmus H. Hinnanta „days from civil“).
pub fn dni_od_1970(r: i32, m: u32, d: u32) -> i64 {
    orchidea_pomocky::datum::dni_z_datumu(i64::from(r), m, d)
}

/// Občiansky dátum a čas zo sekúnd od 1970.
pub fn z_unix(s: u64) -> Cas {
    let (dni, sek) = ((s / 86_400) as i64, s % 86_400);
    // občiansky dátum z počtu dní (spoločný balík pomôcok, H423)
    let (r, m, d) = orchidea_pomocky::datum::datum_z_dni(dni);
    let r = r as i32;
    (r, m, d, (sek / 3600) as u32, (sek / 60 % 60) as u32, (sek % 60) as u32)
}
