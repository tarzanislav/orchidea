//! Čísla podľa jazyka (A16, R9; vlastník 28. 11. 2026): v češtine a slovenčine desatinná čiarka a medzera medzi
//! tisícami („1 234 567,5“), v angličtine desatinná bodka a čiarka medzi tisícami („1,234,567.5“).
//!
//! Medzi tisícami je **nedeliteľná medzera** (U+00A0) a záporné číslo má **znamienko mínus** (U+2212) – písmo STONKA
//! ich má od 5. 12. 2026 (C f03b09a); predtým obyčajná medzera a spojovník.

use crate::Jazyk;

/// Oddeľovač tisícov v češtine a slovenčine – nedeliteľná medzera (číslo sa nezalomí).
pub const MEDZERA_TISICOV: char = '\u{00A0}';

/// Znamienko mínus (nie spojovník) pre záporné čísla vo všetkých jazykoch.
pub const MINUS: char = '\u{2212}';

fn oddelovace(j: Jazyk) -> (char, char) {
    match j {
        Jazyk::Cs | Jazyk::Sk => (MEDZERA_TISICOV, ','),
        Jazyk::En => (',', '.'),
    }
}

/// Cifry celej časti po trojiciach zľava doprava.
fn zoskup(cifry: &str, tisice: char) -> String {
    let mut s = String::with_capacity(cifry.len() + cifry.len() / 3);
    for (i, c) in cifry.chars().enumerate() {
        if i > 0 && (cifry.len() - i).is_multiple_of(3) {
            s.push(tisice);
        }
        s.push(c);
    }
    s
}

/// Celé číslo: „1 234 567“ (cs, sk), „1,234,567“ (en).
pub fn cele_cislo(x: i64, j: Jazyk) -> String {
    let (tisice, _) = oddelovace(j);
    let cifry = x.unsigned_abs().to_string();
    let s = zoskup(&cifry, tisice);
    if x < 0 { format!("{MINUS}{s}") } else { s }
}

/// Desatinné číslo s `desatinnych` miestami (zaokrúhlené): „1 234,57“ (cs, sk), „1,234.57“ (en). Nekonečno
/// a NaN sa vypíšu ako „–“ (hodnota nie je).
pub fn cislo(x: f64, desatinnych: usize, j: Jazyk) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    let (tisice, ciarka) = oddelovace(j);
    let s = format!("{:.*}", desatinnych, x.abs());
    let (cela, zlomok) = s.split_once('.').unwrap_or((&s, ""));
    let mut v = zoskup(cela, tisice);
    if !zlomok.is_empty() {
        v.push(ciarka);
        v.push_str(zlomok);
    }
    // −0,0 po zaokrúhlení je nula bez znamienka
    let nula = s.bytes().all(|b| b == b'0' || b == b'.');
    if x < 0.0 && !nula { format!("{MINUS}{v}") } else { v }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cisla_v_troch_jazykoch() {
        assert_eq!(cislo(1234567.891, 2, Jazyk::Cs), "1\u{a0}234\u{a0}567,89");
        assert_eq!(cislo(1234567.891, 2, Jazyk::Sk), "1\u{a0}234\u{a0}567,89");
        assert_eq!(cislo(1234567.891, 2, Jazyk::En), "1,234,567.89");
        assert_eq!(cislo(24.5, 1, Jazyk::Sk), "24,5");
        assert_eq!(cislo(24.5, 1, Jazyk::En), "24.5");
        assert_eq!(cislo(999.96, 1, Jazyk::Cs), "1\u{a0}000,0", "zaokrúhlenie prenesie do tisícov");
        assert_eq!(cislo(-1234.5, 1, Jazyk::Cs), "−1\u{a0}234,5");
        assert_eq!(cislo(-0.04, 1, Jazyk::Cs), "0,0", "záporná nula bez znamienka");
        assert_eq!(cislo(1500.0, 0, Jazyk::En), "1,500");
        assert_eq!(cislo(f64::NAN, 1, Jazyk::Cs), "–");
        assert_eq!(cele_cislo(0, Jazyk::Cs), "0");
        assert_eq!(cele_cislo(100, Jazyk::Cs), "100");
        assert_eq!(cele_cislo(1000, Jazyk::Sk), "1\u{a0}000");
        assert_eq!(cele_cislo(-1234567, Jazyk::En), "−1,234,567");
        assert_eq!(
            cele_cislo(i64::MIN, Jazyk::Cs),
            "−9\u{a0}223\u{a0}372\u{a0}036\u{a0}854\u{a0}775\u{a0}808"
        );
    }
}
