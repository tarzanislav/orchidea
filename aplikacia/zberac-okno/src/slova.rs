//! Slová, čísla a časy pre človeka – jeden zápis v celom okne zberača.

use sklenik_merania::cas::{Cas, z_unix};
use sklenik_merania::prehlad::poradie;

/// Miestny čas v sekundách („ako keby“ bol UTC, `prehlad::poradie`) – časy z denníkov sa ním len porovnávajú.
pub type Miestny = i64;

pub const HODINA: i64 = 3600;
pub const DEN: i64 = 86_400;

pub fn z_casu(c: Cas) -> Miestny {
    poradie(c)
}

pub fn na_cas(s: Miestny) -> Cas {
    z_unix(s.max(0) as u64)
}

/// Číslo dňa – na porovnanie „dnes“, „včera“.
pub fn den(s: Miestny) -> i64 {
    s.div_euclid(DEN)
}

/// „14:32“, ráno „9:05“ bez nuly.
pub fn hodiny(s: Miestny) -> String {
    let c = na_cas(s);
    format!("{}:{:02}", c.3, c.4)
}

/// „30. 12.“
pub fn datum(s: Miestny) -> String {
    let c = na_cas(s);
    format!("{}. {}.", c.2, c.1)
}

/// „dnes 14:05“, „včera 21:15“, „26. 12. 10:07“, iný rok aj s rokom.
pub fn kedy(s: Miestny, teraz: Miestny) -> String {
    match den(teraz) - den(s) {
        0 => format!("dnes {}", hodiny(s)),
        1 => format!("včera {}", hodiny(s)),
        _ if na_cas(s).0 != na_cas(teraz).0 => format!("{} {} {}", datum(s), na_cas(s).0, hodiny(s)),
        _ => format!("{} {}", datum(s), hodiny(s)),
    }
}

/// Za slovo „od“, „o“: dnes len „13:50“, inak ako [`kedy`].
pub fn kedy_kratko(s: Miestny, teraz: Miestny) -> String {
    if den(s) == den(teraz) { hodiny(s) } else { kedy(s, teraz) }
}

/// Vetu dokončí časom: „o 13:50“, „včera o 21:15“, „26. 12. o 10:07“.
pub fn o_kedy(s: Miestny, teraz: Miestny) -> String {
    match den(teraz) - den(s) {
        0 => format!("o {}", hodiny(s)),
        1 => format!("včera o {}", hodiny(s)),
        _ => format!("{} o {}", datum(s), hodiny(s)),
    }
}

/// „pred 42 min“; od troch hodín čas („dnes 9:14“, „včera 21:15“).
pub fn pred(s: Miestny, teraz: Miestny) -> String {
    match (teraz - s).max(0) / 60 {
        0 => "pred chvíľou".into(),
        m @ 1..60 => format!("pred {m} min"),
        m @ 60..180 if m % 60 == 0 => format!("pred {} h", m / 60),
        m @ 60..180 => format!("pred {} h {} min", m / 60, m % 60),
        _ => kedy(s, teraz),
    }
}

/// Ako dlho mlčí, na začiatok vety: „42 min“, „2 h 5 min“, „od včera 21:15“.
pub fn ako_dlho(s: Miestny, teraz: Miestny) -> String {
    let t = pred(s, teraz);
    t.strip_prefix("pred ").map_or_else(|| format!("od {}", t.trim_start_matches("dnes ")), Into::into)
}

/// „1 h 12 min“, „48 min“, „40 s“.
pub fn trvanie(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min", s / 60),
        _ if (s / 60).is_multiple_of(60) => format!("{} h", s / 3600),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

/// „streda 30. decembra“
pub fn dlhy_datum(s: Miestny) -> String {
    const MESIACE: [&str; 12] = [
        "januára",
        "februára",
        "marca",
        "apríla",
        "mája",
        "júna",
        "júla",
        "augusta",
        "septembra",
        "októbra",
        "novembra",
        "decembra",
    ];
    let c = na_cas(s);
    format!("{} {}. {}", den_tyzdna(s), c.2, MESIACE[(c.1.clamp(1, 12) - 1) as usize])
}

pub fn den_tyzdna(s: Miestny) -> &'static str {
    const DNI: [&str; 7] = ["pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa"];
    // 1. 1. 1970 bol štvrtok
    DNI[(den(s) + 3).rem_euclid(7) as usize]
}

/// Číslo s čiarkou na `d` miest, bez „,0“ na konci a so skutočným mínusom.
pub fn cislo(x: f64, d: usize) -> String {
    // polovica vždy nahor, aby text a zaokrúhlené číslo vedľa neho sedeli
    let rad = 10f64.powi(d as i32);
    let x = (x * rad).round() / rad;
    let t = format!("{x:.d$}").replace('.', ",");
    let t = if d > 0 { t.trim_end_matches('0').trim_end_matches(',') } else { &t };
    let t = if t == "-0" { "0" } else { t };
    t.replace('-', "−")
}

/// „1 430“ – tisíce oddelené nedeliteľnou medzerou.
pub fn tisice(x: u64) -> String {
    let t = x.to_string();
    let mut v = String::new();
    for (i, z) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            v.push('\u{a0}');
        }
        v.push(z);
    }
    v
}

/// „412 MB“, „1,8 GB“
pub fn velkost(b: u64) -> String {
    const MB: f64 = 1_048_576.0;
    let mb = b as f64 / MB;
    match mb {
        x if x >= 10_240.0 => format!("{} GB", cislo(x / 1024.0, 0)),
        x if x >= 1024.0 => format!("{} GB", cislo(x / 1024.0, 1)),
        x if x >= 10.0 => format!("{} MB", cislo(x, 0)),
        _ => format!("{} MB", cislo(mb, 1)),
    }
}

/// Tvar podľa počtu: 1, 2 až 4, ostatné (aj nula).
pub fn tvar<'a>(n: usize, jeden: &'a str, dva: &'a str, pat: &'a str) -> &'a str {
    match n {
        1 => jeden,
        2..=4 => dva,
        _ => pat,
    }
}

/// „3 krabičky“
pub fn pocet(n: usize, jeden: &str, dva: &str, pat: &str) -> String {
    format!("{n} {}", tvar(n, jeden, dva, pat))
}

pub fn velke_prve(t: &str) -> String {
    let mut z = t.chars();
    z.next().map_or(String::new(), |a| a.to_uppercase().chain(z).collect())
}

#[cfg(test)]
mod skusky {
    use super::*;

    const TERAZ: Cas = (2026, 12, 30, 14, 32, 5);

    #[test]
    fn casy_pre_cloveka() {
        let t = z_casu(TERAZ);
        let s = |c: Cas| z_casu(c);
        assert_eq!(kedy(s((2026, 12, 30, 9, 5, 0)), t), "dnes 9:05");
        assert_eq!(kedy(s((2026, 12, 29, 21, 15, 0)), t), "včera 21:15");
        assert_eq!(kedy(s((2026, 12, 26, 10, 7, 0)), t), "26. 12. 10:07");
        assert_eq!(kedy(s((2025, 12, 26, 10, 7, 0)), t), "26. 12. 2025 10:07");
        assert_eq!(o_kedy(s((2026, 12, 29, 21, 15, 0)), t), "včera o 21:15");
        assert_eq!(pred(s((2026, 12, 30, 13, 50, 0)), t), "pred 42 min");
        assert_eq!(pred(s((2026, 12, 30, 12, 30, 0)), t), "pred 2 h 2 min");
        assert_eq!(pred(s((2026, 12, 30, 9, 14, 0)), t), "dnes 9:14");
        assert_eq!(ako_dlho(s((2026, 12, 30, 13, 50, 0)), t), "42 min");
        assert_eq!(ako_dlho(s((2026, 12, 30, 9, 14, 0)), t), "od 9:14");
        assert_eq!(ako_dlho(s((2026, 12, 26, 10, 7, 0)), t), "od 26. 12. 10:07");
        assert_eq!(dlhy_datum(t), "streda 30. decembra");
    }

    #[test]
    fn cisla_a_mnozstva() {
        assert_eq!(cislo(-2.0, 1), "−2");
        assert_eq!(cislo(0.04, 1), "0");
        assert_eq!(cislo(-0.04, 1), "0");
        assert_eq!(cislo(99.84, 1), "99,8");
        assert_eq!(cislo(200.0, 0), "200");
        assert_eq!(cislo(64.5, 0), "65");
        assert_eq!(tisice(1430), "1\u{a0}430");
        assert_eq!(tisice(96), "96");
        assert_eq!(velkost(412 << 20), "412 MB");
        assert_eq!(velkost(1843 << 20), "1,8 GB");
        assert_eq!(velkost(212 << 30), "212 GB");
        assert_eq!(trvanie(4320.0), "1 h 12 min");
        assert_eq!(trvanie(3600.0), "1 h");
        assert_eq!(pocet(1, "krabička", "krabičky", "krabičiek"), "1 krabička");
        assert_eq!(pocet(0, "krabička", "krabičky", "krabičiek"), "0 krabičiek");
        assert_eq!(velke_prve("áno"), "Áno");
    }
}
