//! Témy vzhľadu (Okvetie) – výmenné sady farieb. Všetko ostatné (rozostupy, písmo, tvary) je spoločné v `miery`.
//!
//! Zásady: okolie obrazu je vnemovo neutrálne – sýtosť C\*ab ≤ 2 v CIELAB (nefarbí vnímanie fotky); jediný výrazný
//! akcent je orchideová fialová (odtieň okolo 260°), v každej téme upravená tak, aby splnila kontrast
//! (`kontrast::kontrola`). Svetlé témy nie sú biele – žiadna plocha nie je svetlejšia ako `SVETLA_HRANICA`
//! (požiadavka vlastníka 28. 11. 2026).

use orchidea_pismo::Farba;

/// Najsvetlejšia povolená plocha svetlej témy (vlastník: „svetlá varianta, ale nie biela“).
pub const SVETLA_HRANICA: Farba = 0xEDEAE5;

/// Text a ikona **priamo na obrázku** (snímka z videa, náhľad, obal) – v každej téme biely na tmavej clone, ktorej
/// krytie sa dopočíta z obrázka (`Kreslic::potrebna_clona`); svetlá clona by film „zmliečnila“.
pub const TEXT_NA_OBRAZE: Farba = 0xFFFFFF;
/// Clona pod textom na obrázku.
pub const CLONA_OBRAZU: Farba = 0x000000;

/// Farby jednej témy vzhľadu podľa úlohy (nie podľa odtieňa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tema {
    /// tvorivé meno témy (v nastaveniach za tradičným opisom v zátvorke)
    pub meno: &'static str,
    /// tradičný opis: „tmavá“, „svetlá teplá“ …
    pub druh: &'static str,
    pub tmava: bool,
    /// téma pre prístupnosť – text 7 : 1 (WCAG 2.2 AAA)
    pub vysoky_kontrast: bool,
    /// plocha okolo fotky a videa
    pub okolie: Farba,
    /// lišty a panely
    pub plocha: Farba,
    /// vyššia vrstva: bubliny, ponuky, karty nad plochou
    pub plocha_vyssia: Farba,
    /// tlačidlá, polia, karty
    pub prvok: Farba,
    pub prvok_pod_mysou: Farba,
    pub prvok_stlaceny: Farba,
    /// jemné oddeľovače (1 bod) – nie sú jedinou hranicou ovládacieho prvku
    pub okraj: Farba,
    /// hranica poľa a výrazný okraj (3 : 1 voči ploche)
    pub okraj_silny: Farba,
    pub text: Farba,
    pub text_druhy: Farba,
    pub text_vypnuty: Farba,
    /// výplň hlavnej akcie, posuvníka, vybraného prvku
    pub akcent: Farba,
    pub akcent_pod_mysou: Farba,
    pub akcent_stlaceny: Farba,
    /// text a ikona na akcente
    pub akcent_text: Farba,
    /// akcent použitý ako farba textu alebo ikony (hrajúca skladba, zapnutý nástroj)
    pub akcent_v_texte: Farba,
    /// rámik zamerania klávesnicou a diaľkovým ovládačom
    pub zameranie: Farba,
    pub uspech: Farba,
    pub hviezda: Farba,
    pub chyba: Farba,
    /// sila tieňa pod plávajúcimi prvkami (krytie jednej vrstvy 0–255)
    pub tien: u8,
    /// **H174, H201:** výzdoba témy podľa ročného obdobia alebo sviatku (ozdoby v pozadí a na Domove, rámik
    /// zamerania, šetrič); [`Vyzdoba::Ziadna`] = bežný vzhľad
    pub vyzdoba: Vyzdoba,
}

/// **H174, H201 (vlastník 9. 12. 22:31 a 10. 12. 20:10):** výzdoba témy – terajšie prostredie ostáva, pribudnú
/// doplnky typické pre ročné obdobie alebo sviatok (`crate::ozdoby`). Farby obsahu sa nemenia, len rámik
/// zamerania (okrem témy Tŕň – prístupnosť).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Vyzdoba {
    /// bežný vzhľad bez ozdôb
    #[default]
    Ziadna,
    /// Zimná orchidea – sneh, vločky, mráz (cencúle)
    Zima,
    /// Vianočná orchidea – zima s vianočnými ozdobami (H174), od 1. adventnej nedele do 7. 1.
    Vianoce,
    /// Jarná orchidea – kvety a púčiky
    Jar,
    /// Letná orchidea – slnko, more, teplé farby
    Leto,
    /// Jesenná orchidea – lístie, hnedá a oranžová
    Jesen,
    /// Valentín – srdiečka
    Valentin,
    /// MDŽ – kvety (karafiáty, tulipány)
    Mdz,
    /// Veľká noc – kraslice, bahniatka
    VelkaNoc,
}

impl Vyzdoba {
    /// Všetky výzdoby s ozdobami (bez [`Vyzdoba::Ziadna`]).
    pub const S_OZDOBAMI: [Vyzdoba; 8] = [
        Vyzdoba::Zima,
        Vyzdoba::Vianoce,
        Vyzdoba::Jar,
        Vyzdoba::Leto,
        Vyzdoba::Jesen,
        Vyzdoba::Valentin,
        Vyzdoba::Mdz,
        Vyzdoba::VelkaNoc,
    ];

    /// Kód výzdoby (meno súboru návrhu, denník).
    pub fn kod(self) -> &'static str {
        match self {
            Vyzdoba::Ziadna => "bezny",
            Vyzdoba::Zima => "zima",
            Vyzdoba::Vianoce => "vianoce",
            Vyzdoba::Jar => "jar",
            Vyzdoba::Leto => "leto",
            Vyzdoba::Jesen => "jesen",
            Vyzdoba::Valentin => "valentin",
            Vyzdoba::Mdz => "mdz",
            Vyzdoba::VelkaNoc => "velka_noc",
        }
    }

    /// Je to zimná výzdoba (sneh v pozadí aj v šetriči)?
    pub fn zimna(self) -> bool {
        matches!(self, Vyzdoba::Zima | Vyzdoba::Vianoce)
    }
}

/// Tmavá – predvolená (schválená vlastníkom 28. 11. 2026).
pub const NOC: Tema = Tema {
    meno: "Noc",
    druh: "tmavá",
    tmava: true,
    vysoky_kontrast: false,
    okolie: 0x131416,
    plocha: 0x1B1D21,
    plocha_vyssia: 0x24272C,
    prvok: 0x262930,
    prvok_pod_mysou: 0x31353D,
    prvok_stlaceny: 0x3B4049,
    okraj: 0x2C3037,
    okraj_silny: 0x767C87,
    text: 0xE9EAEE,
    text_druhy: 0x9DA3AD,
    text_vypnuty: 0x60666F,
    akcent: 0xA77BFF,
    akcent_pod_mysou: 0xB590FF,
    akcent_stlaceny: 0x9566F0,
    akcent_text: 0x15101F,
    akcent_v_texte: 0xBC9BFF,
    zameranie: 0xC9AEFF,
    uspech: 0x4CC38A,
    hviezda: 0xF2C14E,
    chyba: 0xFF7A70,
    tien: 7,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Svetlá teplá – plátno, teplá sivobéžová, nie biela.
pub const LAN: Tema = Tema {
    meno: "Ľan",
    druh: "svetlá teplá",
    tmava: false,
    vysoky_kontrast: false,
    okolie: 0xC1BFBD,
    plocha: 0xE4DFD7,
    plocha_vyssia: 0xEDEAE5,
    prvok: 0xD7D1C8,
    prvok_pod_mysou: 0xCCC5BB,
    prvok_stlaceny: 0xC0B8AD,
    okraj: 0xCBC4B9,
    okraj_silny: 0x786F64,
    text: 0x26221E,
    text_druhy: 0x504942,
    text_vypnuty: 0x9A9288,
    akcent: 0x6638C0,
    akcent_pod_mysou: 0x5A2EB0,
    akcent_stlaceny: 0x4F279C,
    akcent_text: 0xF6F2FF,
    akcent_v_texte: 0x5A2FB2,
    zameranie: 0x5A2EB0,
    uspech: 0x1C7D4E,
    hviezda: 0x8F5E06,
    chyba: 0xA3221B,
    tien: 4,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Svetlá chladná – sivá ako hmla, nie biela.
pub const HMLA: Tema = Tema {
    meno: "Hmla",
    druh: "svetlá chladná",
    tmava: false,
    vysoky_kontrast: false,
    okolie: 0xC0C2C4,
    plocha: 0xDDE0E5,
    plocha_vyssia: 0xE8EAED,
    prvok: 0xD0D4DA,
    prvok_pod_mysou: 0xC4C9D0,
    prvok_stlaceny: 0xB8BEC6,
    okraj: 0xC3C8CF,
    okraj_silny: 0x6C7480,
    text: 0x1D2127,
    text_druhy: 0x434A53,
    text_vypnuty: 0x939AA4,
    akcent: 0x6A3FD0,
    akcent_pod_mysou: 0x5D33BE,
    akcent_stlaceny: 0x512AA8,
    akcent_text: 0xF5F2FF,
    akcent_v_texte: 0x5530B8,
    zameranie: 0x5D33BE,
    uspech: 0x1A7A4C,
    hviezda: 0x94630A,
    chyba: 0xA3221B,
    tien: 4,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Polotmavá – stredná sivá na denné svetlo (obývačka s TV cez deň).
pub const SUMRAK: Tema = Tema {
    meno: "Súmrak",
    druh: "polotmavá",
    tmava: true,
    vysoky_kontrast: false,
    okolie: 0x363739,
    plocha: 0x3E4249,
    plocha_vyssia: 0x484C54,
    prvok: 0x4A4F57,
    prvok_pod_mysou: 0x555A63,
    prvok_stlaceny: 0x60666F,
    okraj: 0x50555D,
    okraj_silny: 0x9AA0AA,
    text: 0xF3F4F6,
    text_druhy: 0xD5D9DE,
    text_vypnuty: 0x8A9099,
    akcent: 0xC3A3FF,
    akcent_pod_mysou: 0xD0B6FF,
    akcent_stlaceny: 0xB28CFF,
    akcent_text: 0x1A1226,
    akcent_v_texte: 0xDCC9FF,
    zameranie: 0xD9C4FF,
    uspech: 0x6FD9A4,
    hviezda: 0xF5CC66,
    chyba: 0xFFB0A8,
    tien: 8,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Vysoký kontrast – prístupnosť (text aspoň 7 : 1, WCAG 2.2 AAA), výrazné okraje a žltý rámik zamerania.
pub const TRN: Tema = Tema {
    meno: "Tŕň",
    druh: "vysoký kontrast",
    tmava: true,
    vysoky_kontrast: true,
    okolie: 0x000000,
    plocha: 0x000000,
    plocha_vyssia: 0x141414,
    prvok: 0x1C1C1C,
    prvok_pod_mysou: 0x2E2E2E,
    prvok_stlaceny: 0x404040,
    okraj: 0xA0A0A0,
    okraj_silny: 0xFFFFFF,
    text: 0xFFFFFF,
    text_druhy: 0xE6E6E6,
    text_vypnuty: 0x9C9C9C,
    akcent: 0xD2B6FF,
    akcent_pod_mysou: 0xE0CCFF,
    akcent_stlaceny: 0xC3A0FF,
    akcent_text: 0x000000,
    akcent_v_texte: 0xD2B6FF,
    zameranie: 0xFFE14D,
    uspech: 0x7CF0B4,
    hviezda: 0xFFD24D,
    chyba: 0xFF9C94,
    tien: 0,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Čierna – pre OLED televízory a obrazovky (čierny bod nesvieti: menej energie a tepla – chladný systém).
pub const POLNOC: Tema = Tema {
    meno: "Polnoc",
    druh: "čierna pre OLED",
    tmava: true,
    vysoky_kontrast: false,
    okolie: 0x000000,
    plocha: 0x000000,
    plocha_vyssia: 0x121212,
    prvok: 0x181818,
    prvok_pod_mysou: 0x242424,
    prvok_stlaceny: 0x303030,
    okraj: 0x1F1F1F,
    okraj_silny: 0x6C6C6C,
    text: 0xE4E4E4,
    text_druhy: 0x9C9C9C,
    text_vypnuty: 0x5A5A5A,
    akcent: 0xA77BFF,
    akcent_pod_mysou: 0xB590FF,
    akcent_stlaceny: 0x9566F0,
    akcent_text: 0x0F0A1A,
    akcent_v_texte: 0xBC9BFF,
    zameranie: 0xC9AEFF,
    uspech: 0x4CC38A,
    hviezda: 0xF2C14E,
    chyba: 0xFF7A70,
    tien: 0,
    vyzdoba: Vyzdoba::Ziadna,
};

/// Všetky témy v poradí ponuky (prvá je predvolená).
pub const TEMY: [&Tema; 6] = [&NOC, &LAN, &HMLA, &SUMRAK, &TRN, &POLNOC];

/// **H174:** vianočný rámik zamerania v tmavých témach – teplé svetlé zlato (iné ako `hviezda` každej témy aj ako
/// zlatá ozdôb, aby skúška „práve jeden rámik“ rámik rozoznala); kontrast voči okoliu, ploche aj prvku ≥ 5,8 : 1.
pub const ZAMERANIE_VIANOCE_TMAVE: Farba = 0xFFD36B;
/// **H174:** vianočný rámik zamerania vo svetlých témach – tmavé zlato (≥ 4,4 : 1 voči okoliu, ≥ 5,4 : 1 voči ploche).
pub const ZAMERANIE_VIANOCE_SVETLE: Farba = 0x6E4700;

/// Vianočná Noc – predvolená téma TV so zlatým rámikom a ozdobami.
pub const NOC_VIANOCE: Tema =
    Tema { meno: "Noc (Vianoce)", zameranie: ZAMERANIE_VIANOCE_TMAVE, vyzdoba: Vyzdoba::Vianoce, ..NOC };
pub const LAN_VIANOCE: Tema =
    Tema { meno: "Ľan (Vianoce)", zameranie: ZAMERANIE_VIANOCE_SVETLE, vyzdoba: Vyzdoba::Vianoce, ..LAN };
pub const HMLA_VIANOCE: Tema =
    Tema { meno: "Hmla (Vianoce)", zameranie: ZAMERANIE_VIANOCE_SVETLE, vyzdoba: Vyzdoba::Vianoce, ..HMLA };
pub const SUMRAK_VIANOCE: Tema = Tema {
    meno: "Súmrak (Vianoce)",
    zameranie: ZAMERANIE_VIANOCE_TMAVE,
    vyzdoba: Vyzdoba::Vianoce,
    ..SUMRAK
};
/// Tŕň (prístupnosť) si nechá žltý rámik – len ozdoby mimo obsahu.
pub const TRN_VIANOCE: Tema = Tema { meno: "Tŕň (Vianoce)", vyzdoba: Vyzdoba::Vianoce, ..TRN };
pub const POLNOC_VIANOCE: Tema = Tema {
    meno: "Polnoc (Vianoce)",
    zameranie: ZAMERANIE_VIANOCE_TMAVE,
    vyzdoba: Vyzdoba::Vianoce,
    ..POLNOC
};

/// **H174:** vianočné varianty tém v poradí [`TEMY`].
pub const VIANOCNE: [&Tema; 6] =
    [&NOC_VIANOCE, &LAN_VIANOCE, &HMLA_VIANOCE, &SUMRAK_VIANOCE, &TRN_VIANOCE, &POLNOC_VIANOCE];

/// **H201:** rámiky zamerania výzdob (tmavé témy, svetlé témy) – kontrast voči okoliu, ploche, vyššej ploche
/// a prvku každej témy aj voči pozadiu Domova ≥ 4,5 : 1 (skúška `h201_varianty_vyzdob`); každá iná ako farby
/// iných úloh témy (skúška „práve jeden rámik“ hľadá presnú farbu).
pub const ZAMERANIE_ZIMA: (Farba, Farba) = (0xB8E4FF, 0x0B4A70);
pub const ZAMERANIE_JAR: (Farba, Farba) = (0xA6EC8C, 0x235A0C);
pub const ZAMERANIE_LETO: (Farba, Farba) = (0xFFCBAC, 0x7E320C);
pub const ZAMERANIE_JESEN: (Farba, Farba) = (0xFFCB85, 0x723800);
pub const ZAMERANIE_VALENTIN: (Farba, Farba) = (0xFFC2DA, 0x8A1A4E);
pub const ZAMERANIE_MDZ: (Farba, Farba) = (0xF9C6FF, 0x7A1C82);
pub const ZAMERANIE_VELKA_NOC: (Farba, Farba) = (0xDDF27C, 0x3F4D00);

/// Varianta témy `t` s výzdobou `v`, menom `meno` a rámikom zamerania (tmavý, svetlý); Tŕň si rámik nechá.
const fn varianta(t: &Tema, meno: &'static str, v: Vyzdoba, ramik: (Farba, Farba)) -> Tema {
    let mut x = *t;
    x.meno = meno;
    x.vyzdoba = v;
    if !t.vysoky_kontrast {
        x.zameranie = if t.tmava { ramik.0 } else { ramik.1 };
    }
    x
}

/// Varianty všetkých šiestich tém (poradie [`TEMY`]) s výzdobou `$v` a menom „Noc (`$s`)“ …
macro_rules! varianty {
    ($v:expr, $s:literal, $ramik:expr) => {
        [
            varianta(&NOC, concat!("Noc (", $s, ")"), $v, $ramik),
            varianta(&LAN, concat!("Ľan (", $s, ")"), $v, $ramik),
            varianta(&HMLA, concat!("Hmla (", $s, ")"), $v, $ramik),
            varianta(&SUMRAK, concat!("Súmrak (", $s, ")"), $v, $ramik),
            varianta(&TRN, concat!("Tŕň (", $s, ")"), $v, $ramik),
            varianta(&POLNOC, concat!("Polnoc (", $s, ")"), $v, $ramik),
        ]
    };
}

/// **H201:** zimné varianty tém (Zimná orchidea bez vianočných ozdôb).
pub static ZIMNE: [Tema; 6] = varianty!(Vyzdoba::Zima, "Zima", ZAMERANIE_ZIMA);
/// **H201:** jarné varianty tém.
pub static JARNE: [Tema; 6] = varianty!(Vyzdoba::Jar, "Jar", ZAMERANIE_JAR);
/// **H201:** letné varianty tém.
pub static LETNE: [Tema; 6] = varianty!(Vyzdoba::Leto, "Leto", ZAMERANIE_LETO);
/// **H201:** jesenné varianty tém.
pub static JESENNE: [Tema; 6] = varianty!(Vyzdoba::Jesen, "Jeseň", ZAMERANIE_JESEN);
/// **H201:** valentínske varianty tém.
pub static VALENTINSKE: [Tema; 6] = varianty!(Vyzdoba::Valentin, "Valentín", ZAMERANIE_VALENTIN);
/// **H201:** varianty tém k MDŽ.
pub static MDZ: [Tema; 6] = varianty!(Vyzdoba::Mdz, "MDŽ", ZAMERANIE_MDZ);
/// **H201:** veľkonočné varianty tém.
pub static VELKONOCNE: [Tema; 6] = varianty!(Vyzdoba::VelkaNoc, "Veľká noc", ZAMERANIE_VELKA_NOC);

/// Poradie témy `t` (bežnej aj s výzdobou – meno „Noc (Jar)“) v [`TEMY`]; neznáma = 0 (Noc).
fn poradie(t: &Tema) -> usize {
    let zaklad = t.meno.split(" (").next().unwrap_or(t.meno);
    TEMY.iter().position(|x| x.meno == zaklad).unwrap_or(0)
}

/// **H201:** varianta témy `t` (bežnej aj s inou výzdobou) s výzdobou `v`; [`Vyzdoba::Ziadna`] = bežná téma.
pub fn s_vyzdobou(t: &Tema, v: Vyzdoba) -> &'static Tema {
    let i = poradie(t);
    match v {
        Vyzdoba::Ziadna => TEMY[i],
        Vyzdoba::Vianoce => VIANOCNE[i],
        Vyzdoba::Zima => &ZIMNE[i],
        Vyzdoba::Jar => &JARNE[i],
        Vyzdoba::Leto => &LETNE[i],
        Vyzdoba::Jesen => &JESENNE[i],
        Vyzdoba::Valentin => &VALENTINSKE[i],
        Vyzdoba::Mdz => &MDZ[i],
        Vyzdoba::VelkaNoc => &VELKONOCNE[i],
    }
}

/// **H174:** vianočná varianta témy `t` (z vianočnej tá istá).
pub fn vianocna(t: &Tema) -> &'static Tema {
    s_vyzdobou(t, Vyzdoba::Vianoce)
}

/// **H174:** bežná téma k téme `t` (z bežnej tá istá).
pub fn bezna(t: &Tema) -> &'static Tema {
    TEMY[poradie(t)]
}

/// **H201:** všetky varianty tém s výzdobou (8 výzdob × 6 tém) – skúšky kontrastu a návrhy.
pub fn vsetky_s_vyzdobou() -> impl Iterator<Item = &'static Tema> {
    Vyzdoba::S_OZDOBAMI.into_iter().flat_map(|v| TEMY.iter().map(move |t| s_vyzdobou(t, v)))
}

/// Téma podľa tvorivého mena (zapamätaná voľba v nastaveniach); neznáme meno = predvolená.
pub fn podla_mena(meno: &str) -> &'static Tema {
    TEMY.iter().copied().find(|t| t.meno == meno).unwrap_or(&NOC)
}

/// Odtieň farby v stupňoch (0–360) – na skúšku, že akcent ostáva orchideovou fialovou.
pub fn odtien(f: Farba) -> f32 {
    let (r, g, b) = (((f >> 16) & 0xFF) as f32, ((f >> 8) & 0xFF) as f32, (f & 0xFF) as f32);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    if max == min {
        return 0.0;
    }
    let d = max - min;
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::kontrast::svietivost;

    #[test]
    fn svetle_temy_nie_su_biele() {
        let hranica = svietivost(SVETLA_HRANICA);
        for t in TEMY.iter().filter(|t| !t.tmava) {
            for (meno, f) in [
                ("okolie", t.okolie),
                ("plocha", t.plocha),
                ("plocha vyššia", t.plocha_vyssia),
                ("prvok", t.prvok),
                ("prvok pod myšou", t.prvok_pod_mysou),
            ] {
                assert!(
                    svietivost(f) <= hranica + 1e-9,
                    "téma {}: {meno} #{f:06X} je svetlejšia ako hranica",
                    t.meno
                );
            }
        }
    }

    #[test]
    fn akcent_ostava_orchideovou_fialovou() {
        for t in TEMY {
            for f in [t.akcent, t.akcent_pod_mysou, t.akcent_stlaceny, t.akcent_v_texte] {
                let h = odtien(f);
                assert!((252.0..=268.0).contains(&h), "téma {}: akcent #{f:06X} má odtieň {h:.0}°", t.meno);
            }
        }
    }

    #[test]
    fn okolie_obrazu_je_vnemovo_neutralne() {
        // okolie fotky a videa nesmie farbiť vnímanie obrazu (zásada ISO 3664 / ISO 12646 – neutrálne okolie);
        // vlastné prísne kritérium: sýtosť C*ab ≤ 2 v CIELAB (D65); teplý či studený nádych témy patrí na panely
        for t in TEMY {
            let c = crate::kontrast::sytost(t.okolie);
            assert!(c <= 2.0, "téma {}: okolie #{:06X} má C*ab {c:.2}", t.meno, t.okolie);
        }
    }

    /// H174: vianočná varianta sa od bežnej líši len menom, rámikom zamerania (okrem Tŕňa) a príznakom; rámik nie
    /// je zhodný so žiadnou inou farbou témy (skúška „práve jeden rámik“ hľadá presnú farbu).
    #[test]
    fn h174_vianocne_varianty() {
        for (b, v) in TEMY.iter().zip(VIANOCNE) {
            assert_eq!(v.vyzdoba, Vyzdoba::Vianoce);
            assert_eq!(b.vyzdoba, Vyzdoba::Ziadna);
            assert_eq!(Tema { meno: b.meno, zameranie: b.zameranie, vyzdoba: Vyzdoba::Ziadna, ..*v }, **b);
            assert_eq!(vianocna(b), v);
            assert_eq!(vianocna(v), v);
            assert_eq!(bezna(v), *b);
            assert_eq!(bezna(b), *b);
            assert_ne!(v.meno, b.meno);
            if !v.vysoky_kontrast {
                assert_ne!(v.zameranie, b.zameranie, "{}", v.meno);
            }
            for f in [v.hviezda, v.akcent, v.akcent_v_texte, v.uspech, v.chyba, v.text, v.text_druhy] {
                assert_ne!(v.zameranie, f, "{}: rámik má farbu inej úlohy", v.meno);
            }
        }
        assert_eq!(podla_mena("Noc (Vianoce)"), &NOC, "vianočná téma sa neukladá – meno nájde bežnú Noc");
    }

    /// H201: každá výzdoba – varianta sa od bežnej líši len menom, rámikom a výzdobou; rámik má voči okoliu,
    /// plochám a prvku (aj pod myšou) a pozadiu Domova aspoň 4,5 : 1 (vianočný svetlý 4,4 – H174) a nie je zhodný
    /// so žiadnou farbou inej úlohy; mená sú jedinečné a z každej varianty sa dá prejsť na každú inú.
    #[test]
    fn h201_varianty_vyzdob() {
        use crate::kontrast::pomer;
        let mut mena = std::collections::HashSet::new();
        for v in Vyzdoba::S_OZDOBAMI {
            for b in TEMY {
                let t = s_vyzdobou(b, v);
                assert_eq!(t.vyzdoba, v);
                assert!(mena.insert(t.meno), "meno {} dvakrát", t.meno);
                assert_eq!(Tema { meno: b.meno, zameranie: b.zameranie, vyzdoba: Vyzdoba::Ziadna, ..*t }, *b);
                assert_eq!(bezna(t), b);
                for w in Vyzdoba::S_OZDOBAMI {
                    assert_eq!(s_vyzdobou(t, w).vyzdoba, w);
                    assert_eq!(bezna(s_vyzdobou(t, w)), b);
                }
                if t.vysoky_kontrast {
                    assert_eq!(t.zameranie, b.zameranie, "Tŕň si nechá rámik");
                    continue;
                }
                assert_ne!(t.zameranie, b.zameranie, "{}", t.meno);
                let domov = if t.tmava { zmiesaj_farby(t.okolie, t.akcent, 34) } else { t.okolie };
                let min = if v == Vyzdoba::Vianoce && !t.tmava { 4.4 } else { 4.5 };
                for f in [t.okolie, t.plocha, t.plocha_vyssia, t.prvok, t.prvok_pod_mysou, domov] {
                    let p = pomer(t.zameranie, f);
                    assert!(p >= min, "{}: rámik #{:06X} na #{f:06X} {p:.2} : 1", t.meno, t.zameranie);
                }
                for f in [t.hviezda, t.akcent, t.akcent_v_texte, t.uspech, t.chyba, t.text, t.text_druhy] {
                    assert_ne!(t.zameranie, f, "{}: rámik má farbu inej úlohy", t.meno);
                }
            }
        }
        assert_eq!(vsetky_s_vyzdobou().count(), 48);
        assert_eq!(s_vyzdobou(&POLNOC, Vyzdoba::Leto).meno, "Polnoc (Leto)");
        assert_eq!(s_vyzdobou(&LETNE[5], Vyzdoba::Ziadna), &POLNOC);
        assert_eq!(podla_mena("Noc (Jar)"), &NOC, "téma s výzdobou sa neukladá");
    }

    /// Zmiešanie dvoch farieb (krytie `a` z 255) – ako `orchidea_pismo::zmiesaj` (pozadie Domova).
    fn zmiesaj_farby(a: Farba, b: Farba, k: u32) -> Farba {
        let kanal = |s: u32| {
            let (x, y) = ((a >> s) & 0xFF, (b >> s) & 0xFF);
            ((x * (255 - k) + y * k + 127) / 255) << s
        };
        kanal(16) | kanal(8) | kanal(0)
    }

    #[test]
    fn mena_tem_su_jedinecne_a_najdu_sa() {
        for (i, t) in TEMY.iter().enumerate() {
            assert_eq!(podla_mena(t.meno), *t);
            assert!(TEMY[i + 1..].iter().all(|u| u.meno != t.meno));
        }
        assert_eq!(podla_mena("neznáma"), &NOC);
    }
}
