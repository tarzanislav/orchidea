//! **H174 – vianočný vzhľad celého prostredia TV** (vlastník 9. 12. 22:31–22:33, bod 48: „teraz je prostredie
//! prekrásne, ale dajú sa tam dodať pekné vianočné doplnky … skin sa automaticky vráti k terajšiemu“ – **späť 8. 1.**,
//! do 7. 1. vrátane; krabička musí ostať chladná).
//!
//! - **Obdobie** ([`je_obdobie`]): od **1. adventnej nedele** (nedeľa medzi 27. 11. a 3. 12. = 4. nedeľa pred
//!   25. 12. – Veľká noc netreba) do 31. 12. a **1.–7. 1.**; 8. 1. 0:00 späť. Miestny čas SEČ (od novembra do
//!   januára vždy +1 h – letný čas do toho nezasahuje).
//! - **Voľba** ([`VolbaVianoc`]): Automaticky (podľa obdobia) / Vždy / Nikdy – Nastavenia → Vzhľad, slot
//!   `nastavenia` (`vianocny_vzhlad=`).
//! - **Čas neznámy** (krabička bez hodín s batériou pred časom zo siete – SNTP; hostiteľ dá `None`, pravidlo H164):
//!   automatika vypnutá – inak by 1. 1. 1970 zapol Vianoce v lete.
//! - **Téma** ([`tema`]): vianočná varianta (`orchidea_vzhlad::tema::VIANOCNE` – zlatý rámik, snehový rám,
//!   vetvička, znak s hviezdou, sneh šetriča) alebo bežná. Všetky pamäte kreslenia majú tému (meno) v kľúči –
//!   prepnutie ich zneplatní samo.
//! - **Pozdrav** ([`pozdrav`]) v riadku menín: 24.–26. 12. Veselé Vianoce, 31. 12.–1. 1. Šťastný nový rok,
//!   6. 1. Traja králi.

use crate::udalosti::{Cas, Datum};
use orchidea_vzhlad::tema::{self, Tema};

/// Voľba vianočného vzhľadu (Nastavenia → Vzhľad).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VolbaVianoc {
    /// podľa obdobia – od 1. adventnej nedele do 7. 1. (len so známym časom)
    #[default]
    Automaticky,
    Vzdy,
    Nikdy,
}

impl VolbaVianoc {
    /// Voľby v ponuke Nastavení.
    pub const VSETKY: [VolbaVianoc; 3] = [VolbaVianoc::Automaticky, VolbaVianoc::Vzdy, VolbaVianoc::Nikdy];

    /// Kód na karte (`vianocny_vzhlad=`) a v API.
    pub fn kod(self) -> &'static str {
        match self {
            VolbaVianoc::Automaticky => "automaticky",
            VolbaVianoc::Vzdy => "vzdy",
            VolbaVianoc::Nikdy => "nikdy",
        }
    }

    /// Voľba z kódu – bez ohľadu na veľké písmená a diakritiku („vždy“), aj anglicky; neznámy = `None`.
    pub fn z_kodu(t: &str) -> Option<VolbaVianoc> {
        let t: String = t
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'ž' => 'z',
                c => c,
            })
            .collect();
        match t.as_str() {
            "automaticky" | "auto" | "automatic" => Some(VolbaVianoc::Automaticky),
            "vzdy" | "always" => Some(VolbaVianoc::Vzdy),
            "nikdy" | "never" => Some(VolbaVianoc::Nikdy),
            _ => None,
        }
    }

    /// Kľúč textu voľby v katalógu (`nastavenia.vianoce.…`).
    pub fn kluc_textu(self) -> &'static str {
        match self {
            VolbaVianoc::Automaticky => "nastavenia.vianoce.automaticky",
            VolbaVianoc::Vzdy => "nastavenia.vianoce.vzdy",
            VolbaVianoc::Nikdy => "nastavenia.vianoce.nikdy",
        }
    }
}

/// **1. adventná nedeľa** roku `rok` – (mesiac, deň): nedeľa medzi 27. 11. a 3. 12. Deň v týždni 25. 12. je `k`
/// (1 = pondelok … 7 = nedeľa); 4. adventná nedeľa je `25 − k` (pri nedeli o týždeň skôr), 1. o 21 dní skôr –
/// `4 − k`. 12., ak je to aspoň 1., inak `30 + 4 − k`. 11.
pub fn prva_adventna_nedela(rok: i32) -> (u8, u8) {
    let k = orchidea_lokalizacia::datum::den_v_tyzdni(rok, 12, 25) as i32;
    let d = 4 - k;
    if d >= 1 { (12, d as u8) } else { (11, (30 + d) as u8) }
}

/// Patrí dátum do vianočného obdobia (od 1. adventnej nedele do 7. 1. vrátane)?
pub fn je_obdobie(d: Datum) -> bool {
    match d.mesiac {
        1 => d.den <= 7,
        11 | 12 => {
            let (m, den) = prva_adventna_nedela(i32::from(d.rok));
            (d.mesiac, d.den) >= (m, den)
        }
        _ => false,
    }
}

/// Platí vianočný vzhľad pri voľbe `volba` a dátume `datum` (`None` = čas zo siete ešte nie je)?
pub fn plati(volba: VolbaVianoc, datum: Option<Datum>) -> bool {
    match volba {
        VolbaVianoc::Vzdy => true,
        VolbaVianoc::Nikdy => false,
        VolbaVianoc::Automaticky => datum.is_some_and(je_obdobie),
    }
}

/// Téma prostredia: vianočná varianta témy `zaklad` (bežnej aj vianočnej), keď vianočný vzhľad platí, inak bežná.
pub fn tema(zaklad: &Tema, volba: VolbaVianoc, datum: Option<Datum>) -> &'static Tema {
    if plati(volba, datum) { tema::vianocna(zaklad) } else { tema::bezna(zaklad) }
}

/// Kľúč textu pozdravu v deň `d` (24.–26. 12., 31. 12.–1. 1., 6. 1.), inak `None`.
pub fn pozdrav(d: Datum) -> Option<&'static str> {
    match (d.mesiac, d.den) {
        (12, 24..=26) => Some("sviatok.vianoce"),
        (12, 31) | (1, 1) => Some("sviatok.novy_rok"),
        (1, 6) => Some("sviatok.traja_krali"),
        _ => None,
    }
}

/// Pozdrav v deň `d` pri téme `t` – len vo vianočnej variante (voľba Nikdy a čas neznámy = bez pozdravu).
pub fn pozdrav_v_teme(t: &Tema, d: Datum) -> Option<&'static str> {
    (t.sviatok == tema::Sviatok::Vianoce).then(|| pozdrav(d)).flatten()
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
        let a = VolbaVianoc::Automaticky;
        // 2026: od 29. 11., do 7. 1. 2027 vrátane
        assert!(!plati(a, Some(d(2026, 11, 28))));
        assert!(plati(a, Some(d(2026, 11, 29))));
        assert!(plati(a, Some(d(2026, 11, 30))));
        assert!(plati(a, Some(d(2026, 12, 24))));
        assert!(plati(a, Some(d(2026, 12, 31))));
        assert!(plati(a, Some(d(2027, 1, 1))));
        assert!(plati(a, Some(d(2027, 1, 7))));
        assert!(!plati(a, Some(d(2027, 1, 8))));
        assert!(!plati(a, Some(d(2027, 2, 1))));
        // 2028 (priestupný): od 3. 12.; 29. 2. nie
        assert!(!plati(a, Some(d(2028, 12, 2))));
        assert!(plati(a, Some(d(2028, 12, 3))));
        assert!(!plati(a, Some(d(2028, 2, 29))));
        assert!(!plati(a, Some(d(2028, 11, 30))));
        assert!(plati(a, Some(d(2029, 1, 7))));
        // čas neznámy (pred SNTP by bol 1. 1. 1970 – v období!) – automatika nie
        assert!(je_obdobie(d(1970, 1, 1)));
        assert!(!plati(a, None));
        // Vždy a Nikdy
        assert!(plati(VolbaVianoc::Vzdy, Some(d(2026, 7, 15))));
        assert!(plati(VolbaVianoc::Vzdy, None));
        assert!(!plati(VolbaVianoc::Nikdy, Some(d(2026, 12, 24))));
    }

    #[test]
    fn tema_podla_volby() {
        use orchidea_vzhlad::tema::{NOC, NOC_VIANOCE, POLNOC, POLNOC_VIANOCE};
        let a = VolbaVianoc::Automaticky;
        assert_eq!(tema(&NOC, a, Some(d(2026, 12, 10))), &NOC_VIANOCE);
        assert_eq!(tema(&NOC_VIANOCE, a, Some(d(2027, 1, 8))), &NOC);
        assert_eq!(tema(&NOC_VIANOCE, a, None), &NOC);
        assert_eq!(tema(&POLNOC, VolbaVianoc::Vzdy, None), &POLNOC_VIANOCE);
        assert_eq!(tema(&NOC_VIANOCE, VolbaVianoc::Nikdy, Some(d(2026, 12, 24))), &NOC);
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
        assert_eq!(
            pozdrav_v_teme(&orchidea_vzhlad::tema::NOC_VIANOCE, d(2026, 12, 24)),
            Some("sviatok.vianoce")
        );
    }

    #[test]
    fn kody_volby() {
        for v in VolbaVianoc::VSETKY {
            assert_eq!(VolbaVianoc::z_kodu(v.kod()), Some(v));
        }
        assert_eq!(VolbaVianoc::z_kodu(" Vždy "), Some(VolbaVianoc::Vzdy));
        assert_eq!(VolbaVianoc::z_kodu("NEVER"), Some(VolbaVianoc::Nikdy));
        assert_eq!(VolbaVianoc::z_kodu("ano"), None);
        assert_eq!(VolbaVianoc::default(), VolbaVianoc::Automaticky);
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
