//! Čísla podľa jazyka (A16, R9; vlastník 28. 11. 2026): v češtine a slovenčine desatinná čiarka a medzera medzi
//! tisícami („1 234 567,5“), v angličtine desatinná bodka a čiarka medzi tisícami („1,234,567.5“).
//!
//! Medzera medzi tisícami je zatiaľ obyčajná medzera (U+0020) – písmo STONKA nemá pevnú medzeru (U+00A0); keď ju
//! dostane, stačí zmeniť [`MEDZERA_TISICOV`]. Záporné číslo má spojovník namiesto znamienka mínus z toho istého
//! dôvodu (ako `tv::texty::teplota`).

use crate::Jazyk;

/// Oddeľovač tisícov v češtine a slovenčine.
pub const MEDZERA_TISICOV: char = ' ';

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
    if x < 0 { format!("-{s}") } else { s }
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
    if x < 0.0 && !nula { format!("-{v}") } else { v }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cisla_v_troch_jazykoch() {
        assert_eq!(cislo(1234567.891, 2, Jazyk::Cs), "1 234 567,89");
        assert_eq!(cislo(1234567.891, 2, Jazyk::Sk), "1 234 567,89");
        assert_eq!(cislo(1234567.891, 2, Jazyk::En), "1,234,567.89");
        assert_eq!(cislo(24.5, 1, Jazyk::Sk), "24,5");
        assert_eq!(cislo(24.5, 1, Jazyk::En), "24.5");
        assert_eq!(cislo(999.96, 1, Jazyk::Cs), "1 000,0", "zaokrúhlenie prenesie do tisícov");
        assert_eq!(cislo(-1234.5, 1, Jazyk::Cs), "-1 234,5");
        assert_eq!(cislo(-0.04, 1, Jazyk::Cs), "0,0", "záporná nula bez znamienka");
        assert_eq!(cislo(1500.0, 0, Jazyk::En), "1,500");
        assert_eq!(cislo(f64::NAN, 1, Jazyk::Cs), "–");
        assert_eq!(cele_cislo(0, Jazyk::Cs), "0");
        assert_eq!(cele_cislo(100, Jazyk::Cs), "100");
        assert_eq!(cele_cislo(1000, Jazyk::Sk), "1 000");
        assert_eq!(cele_cislo(-1234567, Jazyk::En), "-1,234,567");
        assert_eq!(cele_cislo(i64::MIN, Jazyk::Cs), "-9 223 372 036 854 775 808");
    }
}
