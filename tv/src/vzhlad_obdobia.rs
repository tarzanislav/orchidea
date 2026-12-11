//! **H201 – automatický vzhľad podľa ročného obdobia a sviatku** (vlastník 10. 12. 2026 20:10: „automatický vzhľad
//! podľa ročného obdobia … Zimná orchidea (premenovať Vianočný vzhľad), Jarná, Letná, Jesenná orchidea … Valentín,
//! MDŽ, Veľká noc; Nastavenia: Automaticky / pevne zvolený vzhľad / vypnuté“).
//!
//! - **Kalendár** (`orchidea_lokalizacia::kalendar`): zima 1. 12. – deň pred jarnou rovnodennosťou, jar a leto celé,
//!   jeseň od jesennej rovnodennosti do 30. 11.; Vianoce od 1. adventnej nedele do 7. 1. (v zime – ozdoby H174),
//!   Valentín 11.–16. 2., MDŽ 6.–9. 3., Veľká noc od Kvetnej nedele po Veľkonočný pondelok. Sviatok má prednosť
//!   pred ročným obdobím.
//! - **Voľba** ([`VolbaVzhladu`]): Automaticky (predvolené) / pevne zvolená výzdoba / Bežný (bez ozdôb) –
//!   Nastavenia → Obraz → Vzhľad, slot `nastavenia` (`vzhlad_obdobia=`; staré `vianocny_vzhlad=` sa prevedie –
//!   [`VolbaVzhladu::zo_starej_volby`]).
//! - **Čas neznámy** (pred časom zo siete; hostiteľ dá `None`, pravidlo H164): automatika = bežný vzhľad (inak by
//!   1. 1. 1970 zapol Vianoce).
//! - **Téma** ([`tema`]): varianta témy s výzdobou (`orchidea_vzhlad::tema::s_vyzdobou`) – všetky pamäte kreslenia
//!   majú meno témy v kľúči, zmena o polnoci ich zneplatní samo.

use crate::udalosti::Datum;
use orchidea_lokalizacia::kalendar::{self, Den, RocneObdobie, Sviatok};
use orchidea_vzhlad::tema::{self, Tema, Vyzdoba};

/// Voľba vzhľadu (Nastavenia → Obraz → Vzhľad).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VolbaVzhladu {
    /// podľa ročného obdobia a sviatku (len so známym časom)
    #[default]
    Automaticky,
    Zima,
    Jar,
    Leto,
    Jesen,
    Vianoce,
    Valentin,
    Mdz,
    VelkaNoc,
    /// bez ozdôb
    Bezny,
}

impl VolbaVzhladu {
    /// Voľby v ponuke Nastavení (poradie vlastníka: automaticky, ročné obdobia, sviatky, bežný).
    pub const VSETKY: [VolbaVzhladu; 10] = [
        VolbaVzhladu::Automaticky,
        VolbaVzhladu::Zima,
        VolbaVzhladu::Jar,
        VolbaVzhladu::Leto,
        VolbaVzhladu::Jesen,
        VolbaVzhladu::Vianoce,
        VolbaVzhladu::Valentin,
        VolbaVzhladu::Mdz,
        VolbaVzhladu::VelkaNoc,
        VolbaVzhladu::Bezny,
    ];

    /// Kód na karte (`vzhlad_obdobia=`) a v API.
    pub fn kod(self) -> &'static str {
        match self {
            VolbaVzhladu::Automaticky => "automaticky",
            VolbaVzhladu::Zima => "zima",
            VolbaVzhladu::Jar => "jar",
            VolbaVzhladu::Leto => "leto",
            VolbaVzhladu::Jesen => "jesen",
            VolbaVzhladu::Vianoce => "vianoce",
            VolbaVzhladu::Valentin => "valentin",
            VolbaVzhladu::Mdz => "mdz",
            VolbaVzhladu::VelkaNoc => "velka_noc",
            VolbaVzhladu::Bezny => "bezny",
        }
    }

    /// Voľba z kódu – bez ohľadu na veľké písmená, diakritiku, medzery a pomlčky, aj anglicky; neznámy = `None`.
    pub fn z_kodu(t: &str) -> Option<VolbaVzhladu> {
        let t: String = t
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'á' | 'ä' => 'a',
                'é' | 'ě' => 'e',
                'í' => 'i',
                'ý' => 'y',
                'ó' | 'ô' => 'o',
                'ú' | 'ů' => 'u',
                'č' => 'c',
                'ď' => 'd',
                'ľ' | 'ĺ' => 'l',
                'ň' => 'n',
                'ŕ' | 'ř' => 'r',
                'š' => 's',
                'ť' => 't',
                'ž' => 'z',
                ' ' | '-' | '\'' => '_',
                c => c,
            })
            .collect();
        Some(match t.as_str() {
            "automaticky" | "auto" | "automatic" => VolbaVzhladu::Automaticky,
            "zima" | "zimna" | "winter" => VolbaVzhladu::Zima,
            "jar" | "jaro" | "jarna" | "spring" => VolbaVzhladu::Jar,
            "leto" | "letna" | "summer" => VolbaVzhladu::Leto,
            "jesen" | "jesenna" | "podzim" | "autumn" | "fall" => VolbaVzhladu::Jesen,
            "vianoce" | "vianocna" | "vanoce" | "christmas" => VolbaVzhladu::Vianoce,
            "valentin" | "valentinska" | "valentyn" | "valentine" | "valentines_day" => {
                VolbaVzhladu::Valentin
            }
            "mdz" | "den_zien" | "womens_day" | "women_s_day" => VolbaVzhladu::Mdz,
            "velka_noc" | "velkanoc" | "velkonocna" | "velikonoce" | "easter" => VolbaVzhladu::VelkaNoc,
            "bezny" | "plain" | "ziadny" | "none" | "vypnuty" | "off" => VolbaVzhladu::Bezny,
            _ => return None,
        })
    }

    /// **Prevod starej voľby H174** (`vianocny_vzhlad=automaticky|vzdy|nikdy`): Automaticky ostane, Vždy = pevne
    /// Vianoce, Nikdy = Bežný (bez ozdôb).
    pub fn zo_starej_volby(t: &str) -> Option<VolbaVzhladu> {
        let t = t.trim().to_lowercase().replace('ž', "z");
        match t.as_str() {
            "automaticky" | "auto" | "automatic" => Some(VolbaVzhladu::Automaticky),
            "vzdy" | "always" => Some(VolbaVzhladu::Vianoce),
            "nikdy" | "never" => Some(VolbaVzhladu::Bezny),
            _ => None,
        }
    }

    /// Kľúč textu voľby v katalógu (`nastavenia.vzhlad.…`).
    pub fn kluc_textu(self) -> &'static str {
        match self {
            VolbaVzhladu::Automaticky => "nastavenia.vzhlad.automaticky",
            VolbaVzhladu::Zima => "nastavenia.vzhlad.zima",
            VolbaVzhladu::Jar => "nastavenia.vzhlad.jar",
            VolbaVzhladu::Leto => "nastavenia.vzhlad.leto",
            VolbaVzhladu::Jesen => "nastavenia.vzhlad.jesen",
            VolbaVzhladu::Vianoce => "nastavenia.vzhlad.vianoce",
            VolbaVzhladu::Valentin => "nastavenia.vzhlad.valentin",
            VolbaVzhladu::Mdz => "nastavenia.vzhlad.mdz",
            VolbaVzhladu::VelkaNoc => "nastavenia.vzhlad.velka_noc",
            VolbaVzhladu::Bezny => "nastavenia.vzhlad.bezny",
        }
    }

    /// Kľúč krátkeho textu voľby (hodnota v riadku Nastavení – tvorivé meno bez tradičného opisu by bolo dlhé):
    /// „Zimná orchidea“, „Bežný“ …
    pub fn kluc_kratko(self) -> &'static str {
        match self {
            VolbaVzhladu::Automaticky => "nastavenia.vzhlad.automaticky_kratko",
            VolbaVzhladu::Zima => "nastavenia.vzhlad.zima_kratko",
            VolbaVzhladu::Jar => "nastavenia.vzhlad.jar_kratko",
            VolbaVzhladu::Leto => "nastavenia.vzhlad.leto_kratko",
            VolbaVzhladu::Jesen => "nastavenia.vzhlad.jesen_kratko",
            VolbaVzhladu::Vianoce => "nastavenia.vzhlad.vianoce_kratko",
            VolbaVzhladu::Valentin => "nastavenia.vzhlad.valentin_kratko",
            VolbaVzhladu::Mdz => "nastavenia.vzhlad.mdz_kratko",
            VolbaVzhladu::VelkaNoc => "nastavenia.vzhlad.velka_noc_kratko",
            VolbaVzhladu::Bezny => "nastavenia.vzhlad.bezny_kratko",
        }
    }

    /// Pevne zvolená výzdoba (`None` = automaticky podľa dátumu).
    pub fn pevna(self) -> Option<Vyzdoba> {
        Some(match self {
            VolbaVzhladu::Automaticky => return None,
            VolbaVzhladu::Zima => Vyzdoba::Zima,
            VolbaVzhladu::Jar => Vyzdoba::Jar,
            VolbaVzhladu::Leto => Vyzdoba::Leto,
            VolbaVzhladu::Jesen => Vyzdoba::Jesen,
            VolbaVzhladu::Vianoce => Vyzdoba::Vianoce,
            VolbaVzhladu::Valentin => Vyzdoba::Valentin,
            VolbaVzhladu::Mdz => Vyzdoba::Mdz,
            VolbaVzhladu::VelkaNoc => Vyzdoba::VelkaNoc,
            VolbaVzhladu::Bezny => Vyzdoba::Ziadna,
        })
    }
}

/// Deň kalendára z dátumu Domova.
pub fn den(d: Datum) -> Den {
    Den::novy(i32::from(d.rok), d.mesiac, d.den)
}

/// Výzdoba podľa kalendára v deň `d`: sviatok (Vianoce, Valentín, MDŽ, Veľká noc), inak ročné obdobie.
pub fn vyzdoba_dna(d: Den) -> Vyzdoba {
    let o = kalendar::obdobie(d);
    match o.sviatok {
        Some(Sviatok::Vianoce) => Vyzdoba::Vianoce,
        Some(Sviatok::Valentin) => Vyzdoba::Valentin,
        Some(Sviatok::Mdz) => Vyzdoba::Mdz,
        Some(Sviatok::VelkaNoc) => Vyzdoba::VelkaNoc,
        None => match o.rocne {
            RocneObdobie::Zima => Vyzdoba::Zima,
            RocneObdobie::Jar => Vyzdoba::Jar,
            RocneObdobie::Leto => Vyzdoba::Leto,
            RocneObdobie::Jesen => Vyzdoba::Jesen,
        },
    }
}

/// Výzdoba pri voľbe `volba` a dátume `datum` (`None` = čas zo siete ešte nie je – automatika bez ozdôb).
pub fn vyzdoba(volba: VolbaVzhladu, datum: Option<Datum>) -> Vyzdoba {
    match volba.pevna() {
        Some(v) => v,
        None => datum.map_or(Vyzdoba::Ziadna, |d| vyzdoba_dna(den(d))),
    }
}

/// Téma prostredia: varianta témy `zaklad` (bežnej aj s výzdobou) s výzdobou podľa voľby a dátumu.
pub fn tema(zaklad: &Tema, volba: VolbaVzhladu, datum: Option<Datum>) -> &'static Tema {
    tema::s_vyzdobou(zaklad, vyzdoba(volba, datum))
}

/// Najbližšia zmena automatickej výzdoby po dni `d`: (prvý deň s inou výzdobou, výzdoba) – do denníka.
pub fn najblizsia_zmena(d: Den) -> (Den, Vyzdoba) {
    let teraz = vyzdoba_dna(d);
    let mut n = d;
    for _ in 0..400 {
        n = n.posun(1);
        let v = vyzdoba_dna(n);
        if v != teraz {
            return (n, v);
        }
    }
    (n, teraz)
}

/// Meno výzdoby do denníka (tvorivé meno vzhľadu).
pub fn meno_vyzdoby(v: Vyzdoba) -> &'static str {
    match v {
        Vyzdoba::Ziadna => "Bežný",
        Vyzdoba::Zima => "Zimná orchidea",
        Vyzdoba::Vianoce => "Vianočná orchidea",
        Vyzdoba::Jar => "Jarná orchidea",
        Vyzdoba::Leto => "Letná orchidea",
        Vyzdoba::Jesen => "Jesenná orchidea",
        Vyzdoba::Valentin => "Valentín",
        Vyzdoba::Mdz => "MDŽ",
        Vyzdoba::VelkaNoc => "Veľká noc",
    }
}

/// Meno výzdoby do denníka – rovnaké ako tvorivé meno v Nastaveniach (A, d2): Zimná orchidea (zima bez Vianoc),
/// Vianočná orchidea (Vianoce vnútri zimy), Jarná, Letná, Jesenná orchidea, Valentín, MDŽ, Veľká noc, Bežný.
///
/// Riadok denníka o vzhľade: „TV vzhľad: Vianočná orchidea (automaticky; od 8. 1. 2027 Zimná orchidea)“.
pub fn riadok_dennika(t: &Tema, volba: VolbaVzhladu, datum: Option<Datum>) -> String {
    let meno = meno_vyzdoby(t.vyzdoba);
    let preco = match (volba, datum) {
        (VolbaVzhladu::Automaticky, None) => "automaticky; čas zo siete ešte nie je".to_string(),
        (VolbaVzhladu::Automaticky, Some(d)) => {
            let (kedy, dalsia) = najblizsia_zmena(den(d));
            format!("automaticky; od {kedy} {}", meno_vyzdoby(dalsia))
        }
        (v, _) => format!("pevne {}", v.kod()),
    };
    format!("TV vzhľad: {meno} ({preco})")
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
    fn vyzdoba_podla_kalendara_2026_2027() {
        let a = VolbaVzhladu::Automaticky;
        for (datum, v) in [
            (d(2026, 11, 28), Vyzdoba::Jesen),
            (d(2026, 11, 29), Vyzdoba::Vianoce),
            (d(2026, 12, 11), Vyzdoba::Vianoce),
            (d(2027, 1, 7), Vyzdoba::Vianoce),
            (d(2027, 1, 8), Vyzdoba::Zima),
            (d(2027, 2, 10), Vyzdoba::Zima),
            (d(2027, 2, 11), Vyzdoba::Valentin),
            (d(2027, 2, 16), Vyzdoba::Valentin),
            (d(2027, 2, 17), Vyzdoba::Zima),
            (d(2027, 3, 6), Vyzdoba::Mdz),
            (d(2027, 3, 10), Vyzdoba::Zima),
            (d(2027, 3, 20), Vyzdoba::Jar),
            (d(2027, 3, 21), Vyzdoba::VelkaNoc),
            (d(2027, 3, 29), Vyzdoba::VelkaNoc),
            (d(2027, 3, 30), Vyzdoba::Jar),
            (d(2027, 6, 20), Vyzdoba::Jar),
            (d(2027, 6, 21), Vyzdoba::Leto),
            (d(2027, 9, 22), Vyzdoba::Leto),
            (d(2027, 9, 23), Vyzdoba::Jesen),
            (d(2027, 11, 27), Vyzdoba::Jesen),
            (d(2027, 11, 28), Vyzdoba::Vianoce),
        ] {
            assert_eq!(vyzdoba(a, Some(datum)), v, "{}. {}. {}", datum.den, datum.mesiac, datum.rok);
        }
        // čas neznámy: bez ozdôb; pevná voľba platí aj bez času
        assert_eq!(vyzdoba(a, None), Vyzdoba::Ziadna);
        assert_eq!(vyzdoba(VolbaVzhladu::Leto, None), Vyzdoba::Leto);
        assert_eq!(vyzdoba(VolbaVzhladu::Bezny, Some(d(2026, 12, 24))), Vyzdoba::Ziadna);
        assert_eq!(vyzdoba(VolbaVzhladu::Vianoce, Some(d(2027, 7, 1))), Vyzdoba::Vianoce);
    }

    #[test]
    fn tema_a_zakladna_tema() {
        use orchidea_vzhlad::tema::{NOC, NOC_VIANOCE, POLNOC, s_vyzdobou};
        let a = VolbaVzhladu::Automaticky;
        assert_eq!(tema(&NOC, a, Some(d(2026, 12, 10))), &NOC_VIANOCE);
        assert_eq!(tema(&NOC_VIANOCE, a, Some(d(2027, 1, 8))), s_vyzdobou(&NOC, Vyzdoba::Zima));
        assert_eq!(tema(&NOC_VIANOCE, a, None), &NOC);
        let leto = tema(&POLNOC, VolbaVzhladu::Leto, None);
        assert_eq!((leto.meno, leto.vyzdoba), ("Polnoc (Leto)", Vyzdoba::Leto));
        assert_eq!(tema(leto, VolbaVzhladu::Bezny, None), &POLNOC, "z Polnoci s výzdobou bežná Polnoc");
    }

    #[test]
    fn kody_a_stara_volba() {
        for v in VolbaVzhladu::VSETKY {
            assert_eq!(VolbaVzhladu::z_kodu(v.kod()), Some(v));
        }
        assert_eq!(VolbaVzhladu::z_kodu(" Jeseň "), Some(VolbaVzhladu::Jesen));
        assert_eq!(VolbaVzhladu::z_kodu("Veľká noc"), Some(VolbaVzhladu::VelkaNoc));
        assert_eq!(VolbaVzhladu::z_kodu("MDŽ"), Some(VolbaVzhladu::Mdz));
        assert_eq!(VolbaVzhladu::z_kodu("Bežný"), Some(VolbaVzhladu::Bezny));
        assert_eq!(VolbaVzhladu::z_kodu("EASTER"), Some(VolbaVzhladu::VelkaNoc));
        assert_eq!(VolbaVzhladu::z_kodu("niekedy"), None);
        assert_eq!(VolbaVzhladu::zo_starej_volby("automaticky"), Some(VolbaVzhladu::Automaticky));
        assert_eq!(VolbaVzhladu::zo_starej_volby(" Vždy"), Some(VolbaVzhladu::Vianoce));
        assert_eq!(VolbaVzhladu::zo_starej_volby("nikdy"), Some(VolbaVzhladu::Bezny));
        assert_eq!(VolbaVzhladu::zo_starej_volby("x"), None);
        assert_eq!(VolbaVzhladu::default(), VolbaVzhladu::Automaticky);
    }

    #[test]
    fn najblizsia_zmena_a_riadok() {
        assert_eq!(najblizsia_zmena(Den::novy(2026, 12, 11)), (Den::novy(2027, 1, 8), Vyzdoba::Zima));
        // advent v jeseni: zmena 1. 12. (jeseň → zima) výzdobu nemení
        assert_eq!(najblizsia_zmena(Den::novy(2027, 11, 28)), (Den::novy(2028, 1, 8), Vyzdoba::Zima));
        let t = tema(&orchidea_vzhlad::tema::NOC, VolbaVzhladu::Automaticky, Some(d(2026, 12, 11)));
        let r = riadok_dennika(t, VolbaVzhladu::Automaticky, Some(d(2026, 12, 11)));
        assert_eq!(r, "TV vzhľad: Vianočná orchidea (automaticky; od 8. 1. 2027 Zimná orchidea)");
        let r = riadok_dennika(&orchidea_vzhlad::tema::NOC, VolbaVzhladu::Bezny, None);
        assert_eq!(r, "TV vzhľad: Bežný (pevne bezny)");
    }
}
