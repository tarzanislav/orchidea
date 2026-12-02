//! Zostavenie knižnice LÝRA ako `libmpv.so.2`:
//! - na Linuxe meno pre zavádzač (soname) `libmpv.so.2` – len pre cdylib tohto balíka (ako libmpv z Debianu, R426),
//! - značka verzie `ORCHIDEA-LYRA-VERZIA: <deň. mesiac. rok hh:mm (odtlačok)>` – čas zostavenia z CI
//!   (`ORCHIDEA_CAS` = sekundy od 1970 podľa commitu, ako zberač a KLÍČ) v stredoeurópskom čase, odtlačok z
//!   `GITHUB_SHA`; spúšťač hybridu ju prečíta do záznamu (dohoda F, R426).

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if matches!(os.as_str(), "linux" | "android" | "freebsd" | "netbsd" | "openbsd") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-soname,libmpv.so.2");
    }
    println!("cargo:rerun-if-env-changed=ORCHIDEA_CAS");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    println!("cargo:rerun-if-changed=build.rs");
    let cas: Option<i64> = std::env::var("ORCHIDEA_CAS").ok().and_then(|c| c.trim().parse().ok());
    let odtlacok: String = std::env::var("GITHUB_SHA").unwrap_or_default().chars().take(7).collect();
    let verzia = match (cas, odtlacok.is_empty()) {
        (Some(c), false) => format!("{} ({odtlacok})", datum(c)),
        (Some(c), true) => datum(c),
        (None, false) => odtlacok,
        (None, true) => "vyvojova zostava".to_string(),
    };
    println!("cargo:rustc-env=LYRA_VERZIA={verzia}");
}

/// Dni od 1. 1. 1970 → (rok, mesiac, deň) – gregoriánsky kalendár (počítanie po 400-ročných cykloch).
fn den_na_datum(dni: i64) -> (i64, i64, i64) {
    let z = dni + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Deň v týždni (0 = nedeľa) pre dni od 1. 1. 1970 (štvrtok).
fn den_v_tyzdni(dni: i64) -> i64 {
    (dni + 4).rem_euclid(7)
}

/// (rok, mesiac, deň) → dni od 1. 1. 1970 (opačný prevod k `den_na_datum`).
fn datum_na_den(r: i64, m: i64, d: i64) -> i64 {
    let r = if m <= 2 { r - 1 } else { r };
    let era = r.div_euclid(400);
    let yoe = r.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Posledná nedeľa mesiaca `m` (3 alebo 10) roka `r` ako dni od 1970.
fn posledna_nedela(r: i64, m: i64) -> i64 {
    let posledny = datum_na_den(r, m + 1, 1) - 1;
    posledny - den_v_tyzdni(posledny)
}

/// Čas zostavenia pre človeka v stredoeurópskom čase (SEČ, letný SELČ od poslednej nedele v marci 1:00 UTC do
/// poslednej nedele v októbri 1:00 UTC): „2. 12. 2026 14:31“.
fn datum(cas_s: i64) -> String {
    let dni = cas_s.div_euclid(86_400);
    let (r, _, _) = den_na_datum(dni);
    let leto_od = posledna_nedela(r, 3) * 86_400 + 3600;
    let leto_do = posledna_nedela(r, 10) * 86_400 + 3600;
    let posun = if (leto_od..leto_do).contains(&cas_s) { 7200 } else { 3600 };
    let t = cas_s + posun;
    let (r, m, d) = den_na_datum(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!("{d}. {m}. {r} {:02}:{:02}", s / 3600, s % 3600 / 60)
}
