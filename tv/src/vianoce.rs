//! **H174 – vianočný vzhľad celého prostredia TV** (vlastník 9. 12. 22:31–22:33, bod 48) – od H201 súčasť
//! automatického vzhľadu podľa ročného obdobia ([`crate::vzhlad_obdobia`]; Vianočná orchidea – zima s vianočnými ozdobami od
//! 1. adventnej nedele do 7. 1.). Tu ostáva:
//!
//! - **Obdobie** ([`je_obdobie`], [`prva_adventna_nedela`]) – z `orchidea_lokalizacia::kalendar`;
//! - **Pozdrav** ([`pozdrav`]) v riadku menín: 24.–26. 12. Veselé Vianoce, 31. 12.–1. 1. Šťastný nový rok,
//!   6. 1. Traja králi; **H201** aj 14. 2. Valentín, 8. 3. Deň žien, Veľkonočná nedeľa a pondelok – len vo
//!   výzdobe, ktorej patrí ([`pozdrav_v_teme`]);
//! - **Minúta** ([`minuta`]) – poloha častíc šetriča.

use crate::udalosti::{Cas, Datum};
use orchidea_lokalizacia::kalendar::{self, Den};
use orchidea_vzhlad::tema::{Tema, Vyzdoba};

/// **1. adventná nedeľa** roku `rok` – (mesiac, deň): nedeľa medzi 27. 11. a 3. 12. (4. nedeľa pred 25. 12.).
pub fn prva_adventna_nedela(rok: i32) -> (u8, u8) {
    let d = kalendar::prva_adventna_nedela(rok);
    (d.mesiac, d.den)
}

/// Patrí dátum do vianočného obdobia (od 1. adventnej nedele do 7. 1. vrátane)?
pub fn je_obdobie(d: Datum) -> bool {
    kalendar::Sviatok::Vianoce.rozsah().obsahuje(Den::novy(i32::from(d.rok), d.mesiac, d.den))
}

/// Kľúč textu pozdravu v deň `d` (24.–26. 12., 31. 12.–1. 1., 6. 1., 14. 2., 8. 3., Veľkonočná nedeľa
/// a pondelok), inak `None`.
pub fn pozdrav(d: Datum) -> Option<&'static str> {
    match (d.mesiac, d.den) {
        (12, 24..=26) => return Some("sviatok.vianoce"),
        (12, 31) | (1, 1) => return Some("sviatok.novy_rok"),
        (1, 6) => return Some("sviatok.traja_krali"),
        (2, 14) => return Some("sviatok.valentin"),
        (3, 8) => return Some("sviatok.mdz"),
        _ => {}
    }
    let v = kalendar::velka_noc(i32::from(d.rok));
    let den = Den::novy(i32::from(d.rok), d.mesiac, d.den);
    (den == v || den == v.posun(1)).then_some("sviatok.velka_noc")
}

/// Pozdrav v deň `d` pri téme `t` – len vo výzdobe, ktorej patrí (Vianoce, Valentín, MDŽ, Veľká noc; voľba
/// Bežný a čas neznámy = bez pozdravu).
pub fn pozdrav_v_teme(t: &Tema, d: Datum) -> Option<&'static str> {
    let p = pozdrav(d)?;
    let vyzdoba = match p {
        "sviatok.valentin" => Vyzdoba::Valentin,
        "sviatok.mdz" => Vyzdoba::Mdz,
        "sviatok.velka_noc" => Vyzdoba::VelkaNoc,
        _ => Vyzdoba::Vianoce,
    };
    (t.vyzdoba == vyzdoba).then_some(p)
}

/// Minúty od 1. 1. 1970 miestneho času (dátum a čas Domova) – poloha snehu šetriča (posun raz za minútu).
pub fn minuta(d: Datum, c: Cas) -> i64 {
    // dni od 1. 1. 1970 (gregoriánsky kalendár – „days from civil“, H. Hinnant)
    let (r, m) = (i64::from(d.rok) - i64::from(d.mesiac <= 2), i64::from(d.mesiac));
    let era = r.div_euclid(400);
    let yoe = r.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(d.den) - 1;
    let dni = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    dni * 1440 + i64::from(c.hodina) * 60 + i64::from(c.minuta)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn d(rok: u16, mesiac: u8, den: u8) -> Datum {
        Datum {
            rok,
            mesiac,
            den,
            den_v_tyzdni: orchidea_lokalizacia::datum::den_v_tyzdni(rok as i32, mesiac, den),
        }
    }

    #[test]
    fn prva_adventna_nedela_aj_v_priestupnych_rokoch() {
        for (rok, md) in [
            (2022, (11, 27)),
            (2023, (12, 3)),
            (2024, (12, 1)), // priestupný
            (2025, (11, 30)),
            (2026, (11, 29)),
            (2027, (11, 28)),
            (2028, (12, 3)), // priestupný
            (2029, (12, 2)),
            (2030, (12, 1)),
            (2031, (11, 30)),
            (2032, (11, 28)), // priestupný
            (2033, (11, 27)),
            (2036, (11, 30)), // priestupný
            (2100, (11, 28)), // nepriestupný (deliteľný 100, nie 400)
            (2000, (12, 3)),  // priestupný (deliteľný 400)
        ] {
            assert_eq!(prva_adventna_nedela(rok), md, "{rok}");
            assert_eq!(orchidea_lokalizacia::datum::den_v_tyzdni(rok, md.0, md.1), 7, "{rok}: nedeľa");
        }
        // vždy nedeľa medzi 27. 11. a 3. 12.
        for rok in 1990..2200 {
            let (m, den) = prva_adventna_nedela(rok);
            assert!((m == 11 && den >= 27) || (m == 12 && den <= 3), "{rok}: {den}. {m}.");
            assert_eq!(orchidea_lokalizacia::datum::den_v_tyzdni(rok, m, den), 7, "{rok}");
        }
    }

    #[test]
    fn obdobie_a_prechody() {
        // 2026: od 29. 11., do 7. 1. 2027 vrátane
        assert!(!je_obdobie(d(2026, 11, 28)));
        assert!(je_obdobie(d(2026, 11, 29)));
        assert!(je_obdobie(d(2026, 12, 31)));
        assert!(je_obdobie(d(2027, 1, 7)));
        assert!(!je_obdobie(d(2027, 1, 8)));
        // 2028 (priestupný): od 3. 12.; 29. 2. nie
        assert!(!je_obdobie(d(2028, 12, 2)));
        assert!(je_obdobie(d(2028, 12, 3)));
        assert!(!je_obdobie(d(2028, 2, 29)));
        // pred SNTP by bol 1. 1. 1970 – v období (hostiteľ preto dá `None`, `vzhlad_obdobia`)
        assert!(je_obdobie(d(1970, 1, 1)));
    }

    #[test]
    fn pozdravy() {
        assert_eq!(pozdrav(d(2026, 12, 23)), None);
        for den in 24..=26 {
            assert_eq!(pozdrav(d(2026, 12, den)), Some("sviatok.vianoce"));
        }
        assert_eq!(pozdrav(d(2026, 12, 27)), None);
        assert_eq!(pozdrav(d(2026, 12, 31)), Some("sviatok.novy_rok"));
        assert_eq!(pozdrav(d(2027, 1, 1)), Some("sviatok.novy_rok"));
        assert_eq!(pozdrav(d(2027, 1, 2)), None);
        assert_eq!(pozdrav(d(2027, 1, 6)), Some("sviatok.traja_krali"));
        assert_eq!(pozdrav_v_teme(&orchidea_vzhlad::tema::NOC, d(2026, 12, 24)), None);
        // H201: Valentín, MDŽ, Veľká noc 2027 (28. 3.) – len vo svojej výzdobe
        use orchidea_vzhlad::tema::{NOC, s_vyzdobou};
        assert_eq!(pozdrav(d(2027, 2, 14)), Some("sviatok.valentin"));
        assert_eq!(pozdrav(d(2027, 3, 8)), Some("sviatok.mdz"));
        assert_eq!(pozdrav(d(2027, 3, 27)), None);
        assert_eq!(pozdrav(d(2027, 3, 28)), Some("sviatok.velka_noc"));
        assert_eq!(pozdrav(d(2027, 3, 29)), Some("sviatok.velka_noc"));
        assert_eq!(pozdrav(d(2027, 3, 30)), None);
        let v = |x| s_vyzdobou(&NOC, x);
        assert_eq!(pozdrav_v_teme(v(Vyzdoba::Valentin), d(2027, 2, 14)), Some("sviatok.valentin"));
        assert_eq!(pozdrav_v_teme(v(Vyzdoba::Zima), d(2027, 2, 14)), None);
        assert_eq!(pozdrav_v_teme(v(Vyzdoba::VelkaNoc), d(2027, 3, 29)), Some("sviatok.velka_noc"));
        assert_eq!(pozdrav_v_teme(v(Vyzdoba::Valentin), d(2026, 12, 24)), None);
        assert_eq!(
            pozdrav_v_teme(&orchidea_vzhlad::tema::NOC_VIANOCE, d(2026, 12, 24)),
            Some("sviatok.vianoce")
        );
    }

    #[test]
    fn minuta_od_1970() {
        let c = |hodina, minuta| Cas { hodina, minuta };
        assert_eq!(minuta(d(1970, 1, 1), c(0, 0)), 0);
        assert_eq!(minuta(d(1970, 1, 2), c(0, 1)), 1441);
        // cez koniec mesiaca a priestupný deň plynulo
        assert_eq!(minuta(d(2028, 3, 1), c(0, 0)) - minuta(d(2028, 2, 29), c(23, 59)), 1);
        assert_eq!(minuta(d(2027, 1, 1), c(0, 0)) - minuta(d(2026, 12, 31), c(23, 59)), 1);
    }
}
