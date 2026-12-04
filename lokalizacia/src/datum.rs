//! Dátum a čas podľa jazyka (A16, R9; vlastník 28. 11. 2026): čas vždy 24-hodinový, týždeň od pondelka (ISO 8601),
//! v češtine a slovenčine mesiac v druhom páde za číslom dňa („sobota 28. listopadu 2026“, „sobota 28. novembra
//! 2026“), v angličtine britské poradie („Saturday 28 November 2026“).
//!
//! Gregoriánsky kalendár aj pred rokom 1582 (proleptický) – deň v týždni sa počíta z počtu dní od 1. 1. roku 1
//! (pondelok).

use crate::Jazyk;

/// Prvý deň týždňa: pondelok (1 = pondelok … 7 = nedeľa, ISO 8601) – vo všetkých troch jazykoch.
pub const PRVY_DEN_TYZDNA: u8 = 1;

/// Priestupný rok gregoriánskeho kalendára.
pub fn je_priestupny(rok: i32) -> bool {
    rok.rem_euclid(4) == 0 && (rok.rem_euclid(100) != 0 || rok.rem_euclid(400) == 0)
}

/// Počet dní v mesiaci (1–12); neplatný mesiac = 0.
pub fn dni_v_mesiaci(rok: i32, mesiac: u8) -> u8 {
    match mesiac {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if je_priestupny(rok) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Je to skutočný dátum? (29. 2. len v priestupnom roku.)
pub fn platny_datum(rok: i32, mesiac: u8, den: u8) -> bool {
    den >= 1 && den <= dni_v_mesiaci(rok, mesiac)
}

/// Dni pred prvým dňom mesiaca v nepriestupnom roku.
const DNI_PRED_MESIACOM: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];

/// Počet dní od 1. 1. roku 1 (pondelok) – proleptický gregoriánsky kalendár; mesiac mimo 1–12 sa obmedzí.
fn dni_od_roku_1(rok: i32, mesiac: u8, den: u8) -> i64 {
    let r = i64::from(rok) - 1;
    let mesiac = mesiac.clamp(1, 12);
    let mut n = r * 365 + r.div_euclid(4) - r.div_euclid(100) + r.div_euclid(400);
    n += DNI_PRED_MESIACOM[usize::from(mesiac - 1)];
    if mesiac > 2 && je_priestupny(rok) {
        n += 1;
    }
    n + i64::from(den) - 1
}

/// Deň v týždni: 1 = pondelok … 7 = nedeľa (ISO 8601).
pub fn den_v_tyzdni(rok: i32, mesiac: u8, den: u8) -> u8 {
    (dni_od_roku_1(rok, mesiac, den).rem_euclid(7) + 1) as u8
}

const DNI: [[&str; 7]; 3] = [
    ["pondělí", "úterý", "středa", "čtvrtek", "pátek", "sobota", "neděle"],
    ["pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa"],
    ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
];
const DNI_KRATKO: [[&str; 7]; 3] = [
    ["po", "út", "st", "čt", "pá", "so", "ne"],
    ["po", "ut", "st", "št", "pi", "so", "ne"],
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
];
/// Mesiac v prvom páde (nadpis kalendára, ponuka).
const MESIACE: [[&str; 12]; 3] = [
    [
        "leden",
        "únor",
        "březen",
        "duben",
        "květen",
        "červen",
        "červenec",
        "srpen",
        "září",
        "říjen",
        "listopad",
        "prosinec",
    ],
    [
        "január",
        "február",
        "marec",
        "apríl",
        "máj",
        "jún",
        "júl",
        "august",
        "september",
        "október",
        "november",
        "december",
    ],
    [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
];
/// Mesiac v druhom páde – za číslom dňa v dátume („28. listopadu“, „28. novembra“).
const MESIACE_V_DATUME: [[&str; 12]; 3] = [
    [
        "ledna",
        "února",
        "března",
        "dubna",
        "května",
        "června",
        "července",
        "srpna",
        "září",
        "října",
        "listopadu",
        "prosince",
    ],
    [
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
    ],
    MESIACE[2],
];

fn i_jazyka(j: Jazyk) -> usize {
    match j {
        Jazyk::Cs => 0,
        Jazyk::Sk => 1,
        Jazyk::En => 2,
    }
}

fn i_dna(den_v_tyzdni: u8) -> usize {
    usize::from(den_v_tyzdni.clamp(1, 7) - 1)
}

fn i_mesiaca(mesiac: u8) -> usize {
    usize::from(mesiac.clamp(1, 12) - 1)
}

/// Deň v týždni slovom (1 = pondelok … 7 = nedeľa): „sobota“, „Saturday“.
pub fn nazov_dna(den_v_tyzdni: u8, j: Jazyk) -> &'static str {
    DNI[i_jazyka(j)][i_dna(den_v_tyzdni)]
}

/// Skratka dňa v týždni: „so“, „Sat“.
pub fn nazov_dna_kratko(den_v_tyzdni: u8, j: Jazyk) -> &'static str {
    DNI_KRATKO[i_jazyka(j)][i_dna(den_v_tyzdni)]
}

/// Mesiac v prvom páde (1–12): „listopad“, „november“, „November“.
pub fn nazov_mesiaca(mesiac: u8, j: Jazyk) -> &'static str {
    MESIACE[i_jazyka(j)][i_mesiaca(mesiac)]
}

/// Mesiac tak, ako stojí v dátume za číslom dňa – v češtine a slovenčine druhý pád: „listopadu“, „novembra“.
pub fn mesiac_v_datume(mesiac: u8, j: Jazyk) -> &'static str {
    MESIACE_V_DATUME[i_jazyka(j)][i_mesiaca(mesiac)]
}

/// Dátum bez roka s dňom v týždni (Domov): „sobota 28. listopadu“, „sobota 28. novembra“, „Saturday 28 November“.
pub fn datum_bez_roka(rok: i32, mesiac: u8, den: u8, j: Jazyk) -> String {
    let dt = nazov_dna(den_v_tyzdni(rok, mesiac, den), j);
    let m = mesiac_v_datume(mesiac, j);
    match j {
        Jazyk::Cs | Jazyk::Sk => format!("{dt} {den}. {m}"),
        Jazyk::En => format!("{dt} {den} {m}"),
    }
}

/// Dlhý dátum s dňom v týždni a rokom: „sobota 28. listopadu 2026“, „sobota 28. novembra 2026“,
/// „Saturday 28 November 2026“ (britské poradie – deň pred mesiacom, bez čiarky).
pub fn datum_dlhy(rok: i32, mesiac: u8, den: u8, j: Jazyk) -> String {
    format!("{} {rok}", datum_bez_roka(rok, mesiac, den, j))
}

/// Dátum číslami: „28. 11. 2026“ (cs, sk – medzery za bodkami podľa ČSN 01 6910 a STN 01 6910), „28/11/2026“
/// (en – britské poradie).
pub fn datum_cislami(rok: i32, mesiac: u8, den: u8, j: Jazyk) -> String {
    match j {
        Jazyk::Cs | Jazyk::Sk => format!("{den}. {mesiac}. {rok}"),
        Jazyk::En => format!("{den:02}/{mesiac:02}/{rok}"),
    }
}

/// Čas – vždy 24-hodinový, s nulou na začiatku: „07:05“, „23:59“ (rovnako vo všetkých jazykoch).
pub fn cas(hodina: u8, minuta: u8) -> String {
    format!("{hodina:02}:{minuta:02}")
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn den_v_tyzdni_znamych_datumov() {
        // overené nezávisle (kalendár Pythonu, datetime.isoweekday)
        for (r, m, d, dt) in [
            (2026, 11, 28, 6),
            (2026, 12, 4, 5),
            (2024, 2, 29, 4),
            (2028, 2, 29, 2),
            (2000, 1, 1, 6),
            (1970, 1, 1, 4),
            (1900, 3, 1, 4),
            (2100, 2, 28, 7),
            (1, 1, 1, 1),
            (2027, 1, 4, 1),
        ] {
            assert_eq!(den_v_tyzdni(r, m, d), dt, "{d}. {m}. {r}");
        }
        assert_eq!(PRVY_DEN_TYZDNA, 1, "týždeň od pondelka");
    }

    #[test]
    fn priestupne_roky_a_29_februar() {
        assert!(je_priestupny(2024) && je_priestupny(2000) && !je_priestupny(1900) && !je_priestupny(2026));
        assert!(platny_datum(2028, 2, 29) && !platny_datum(2026, 2, 29));
        assert!(!platny_datum(2026, 4, 31) && !platny_datum(2026, 13, 1) && !platny_datum(2026, 1, 0));
        assert_eq!((1..=12).map(|m| u32::from(dni_v_mesiaci(2024, m))).sum::<u32>(), 366);
        assert_eq!((1..=12).map(|m| u32::from(dni_v_mesiaci(2026, m))).sum::<u32>(), 365);
        // dni idú za sebou aj cez koniec februára a roka
        assert_eq!(dni_od_roku_1(2024, 3, 1) - dni_od_roku_1(2024, 2, 29), 1);
        assert_eq!(dni_od_roku_1(2027, 1, 1) - dni_od_roku_1(2026, 12, 31), 1);
    }

    #[test]
    fn dlhy_datum_v_troch_jazykoch() {
        assert_eq!(datum_dlhy(2026, 11, 28, Jazyk::Cs), "sobota 28. listopadu 2026");
        assert_eq!(datum_dlhy(2026, 11, 28, Jazyk::Sk), "sobota 28. novembra 2026");
        assert_eq!(datum_dlhy(2026, 11, 28, Jazyk::En), "Saturday 28 November 2026");
        // 29. február a druhý pád mesiaca
        assert_eq!(datum_dlhy(2028, 2, 29, Jazyk::Cs), "úterý 29. února 2028");
        assert_eq!(datum_dlhy(2028, 2, 29, Jazyk::Sk), "utorok 29. februára 2028");
        assert_eq!(datum_dlhy(2028, 2, 29, Jazyk::En), "Tuesday 29 February 2028");
        assert_eq!(datum_dlhy(2026, 7, 5, Jazyk::Cs), "neděle 5. července 2026");
        assert_eq!(datum_dlhy(2026, 7, 5, Jazyk::Sk), "nedeľa 5. júla 2026");
        assert_eq!(datum_bez_roka(2026, 11, 30, Jazyk::Cs), "pondělí 30. listopadu");
        assert_eq!(datum_bez_roka(2026, 11, 30, Jazyk::En), "Monday 30 November");
    }

    #[test]
    fn mesiace_dni_cislami_a_cas() {
        assert_eq!(nazov_mesiaca(11, Jazyk::Cs), "listopad");
        assert_eq!(mesiac_v_datume(11, Jazyk::Cs), "listopadu");
        assert_eq!(nazov_mesiaca(5, Jazyk::Sk), "máj");
        assert_eq!(mesiac_v_datume(5, Jazyk::Sk), "mája");
        assert_eq!(mesiac_v_datume(9, Jazyk::Cs), "září");
        assert_eq!(mesiac_v_datume(12, Jazyk::En), "December");
        assert_eq!(nazov_dna_kratko(4, Jazyk::Cs), "čt");
        assert_eq!(nazov_dna_kratko(4, Jazyk::Sk), "št");
        assert_eq!(nazov_dna_kratko(7, Jazyk::En), "Sun");
        for j in Jazyk::VSETKY {
            assert!((1..=7).all(|d| !nazov_dna(d, j).is_empty()));
            assert!((1..=12).all(|m| !nazov_mesiaca(m, j).is_empty() && !mesiac_v_datume(m, j).is_empty()));
        }
        assert_eq!(datum_cislami(2026, 12, 4, Jazyk::Sk), "4. 12. 2026");
        assert_eq!(datum_cislami(2026, 12, 4, Jazyk::En), "04/12/2026");
        assert_eq!(cas(7, 5), "07:05");
        assert_eq!(cas(23, 59), "23:59");
        assert_eq!(cas(0, 0), "00:00");
    }
}
