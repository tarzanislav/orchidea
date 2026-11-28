//! Katalóg textov domovskej obrazovky TV (Domov) – čeština (predvolená), slovenčina, angličtina.
//!
//! **Dočasne tu**, kým nebude balík `lokalizacia` (rozhranie R9, A16): potom sa katalóg presunie tam a táto knižnica
//! bude brať texty z neho. V kreslení sa texty nepíšu napevno – len cez kľúče [`Text`] a funkcie tohto modulu.
//! Úplnosť zaručuje prekladač (každý kľúč má vetvu pre každý jazyk); skúška overuje neprázdne texty.

use crate::udalosti::{Datum, Meniny};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::prvky_tv::StavPocasia;

/// Jazyk prostredia (predvolená čeština – vlastník 28. 11. 2026, 15:56).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Jazyk {
    #[default]
    Cestina,
    Slovencina,
    Anglictina,
}

impl Jazyk {
    pub const VSETKY: [Jazyk; 3] = [Jazyk::Cestina, Jazyk::Slovencina, Jazyk::Anglictina];

    /// Kód jazyka podľa ISO 639-1.
    pub fn kod(self) -> &'static str {
        match self {
            Jazyk::Cestina => "cs",
            Jazyk::Slovencina => "sk",
            Jazyk::Anglictina => "en",
        }
    }
}

/// Kľúč textu domovskej obrazovky TV.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    Aplikacie,
    PokracovatVPozerani,
    Zdroje,
    System,
    PridatModul,
    Pocasie,
    PocasieNastavit,
    /// krátky zdroj údajov v paneli Počasie
    ZdrojPocasiaKratko,
    /// zdroj údajov v okne prvého spustenia
    ZdrojPocasia,
    /// predpona menín („Meniny:“, „Svátek:“, „Name day:“)
    Meniny,
    /// text o súkromí v okne prvého spustenia Počasia
    PocasieSukromie,
    Kraj,
    Obec,
    ZadatMiesto,
    BezPocasia,
}

impl Text {
    pub const VSETKY: [Text; 15] = [
        Text::Aplikacie,
        Text::PokracovatVPozerani,
        Text::Zdroje,
        Text::System,
        Text::PridatModul,
        Text::Pocasie,
        Text::PocasieNastavit,
        Text::ZdrojPocasiaKratko,
        Text::ZdrojPocasia,
        Text::Meniny,
        Text::PocasieSukromie,
        Text::Kraj,
        Text::Obec,
        Text::ZadatMiesto,
        Text::BezPocasia,
    ];
}

/// Text pre kľúč `t` v jazyku `j`.
pub fn text(j: Jazyk, t: Text) -> &'static str {
    use Jazyk::*;
    match (t, j) {
        (Text::Aplikacie, Cestina) => "Aplikace",
        (Text::Aplikacie, Slovencina) => "Aplikácie",
        (Text::Aplikacie, Anglictina) => "Apps",
        (Text::PokracovatVPozerani, Cestina) => "Pokračovat ve sledování",
        (Text::PokracovatVPozerani, Slovencina) => "Pokračovať v pozeraní",
        (Text::PokracovatVPozerani, Anglictina) => "Continue watching",
        (Text::Zdroje, Cestina | Slovencina) => "Zdroje",
        (Text::Zdroje, Anglictina) => "Sources",
        (Text::System, Cestina | Slovencina) => "Systém",
        (Text::System, Anglictina) => "System",
        (Text::PridatModul, Cestina) => "Přidat modul",
        (Text::PridatModul, Slovencina) => "Pridať modul",
        (Text::PridatModul, Anglictina) => "Add module",
        (Text::Pocasie, Cestina) => "Počasí",
        (Text::Pocasie, Slovencina) => "Počasie",
        (Text::Pocasie, Anglictina) => "Weather",
        (Text::PocasieNastavit, Cestina) => "nastaví se výběrem místa",
        (Text::PocasieNastavit, Slovencina) => "nastaví sa výberom miesta",
        (Text::PocasieNastavit, Anglictina) => "set up by choosing a place",
        (Text::ZdrojPocasiaKratko, _) => "Open-Meteo.com · CC BY 4.0",
        (Text::ZdrojPocasia, Cestina) => "Data: Open-Meteo.com (CC BY 4.0)",
        (Text::ZdrojPocasia, Slovencina) => "Údaje: Open-Meteo.com (CC BY 4.0)",
        (Text::ZdrojPocasia, Anglictina) => "Data: Open-Meteo.com (CC BY 4.0)",
        (Text::Meniny, Cestina) => "Svátek:",
        (Text::Meniny, Slovencina) => "Meniny:",
        (Text::Meniny, Anglictina) => "Name day:",
        (Text::PocasieSukromie, Cestina) => {
            "Kvůli počasí krabička pošle službě Open-Meteo jen přibližnou polohu obce (asi 10 km), jednou za \
             hodinu, bez označení krabičky. Seznam obcí je v krabičce – při výběru se nic neposílá. Bez místa se \
             počasí nezobrazí; zapnout ho můžeš později v Nastavení."
        }
        (Text::PocasieSukromie, Slovencina) => {
            "Pre počasie krabička pošle službe Open-Meteo len približnú polohu obce (asi 10 km), raz za hodinu, \
             bez označenia krabičky. Zoznam obcí je v krabičke – pri výbere sa nič neposiela. Bez miesta sa počasie \
             nezobrazí; zapnúť ho môžeš neskôr v Nastaveniach."
        }
        (Text::PocasieSukromie, Anglictina) => {
            "For the weather, the box sends Open-Meteo only the approximate location of the municipality (about \
             10 km), once an hour, without identifying the box. The list of municipalities is stored in the box – \
             nothing is sent while you choose. Without a place, no weather is shown; you can turn it on later in \
             Settings."
        }
        (Text::Kraj, Cestina | Slovencina) => "Kraj",
        (Text::Kraj, Anglictina) => "Region",
        (Text::Obec, Cestina | Slovencina) => "Obec",
        (Text::Obec, Anglictina) => "Municipality",
        (Text::ZadatMiesto, Cestina) => "Zadat místo",
        (Text::ZadatMiesto, Slovencina) => "Zadať miesto",
        (Text::ZadatMiesto, Anglictina) => "Set place",
        (Text::BezPocasia, Cestina) => "Bez počasí",
        (Text::BezPocasia, Slovencina) => "Bez počasia",
        (Text::BezPocasia, Anglictina) => "No weather",
    }
}

/// Meno aplikácie alebo položky na Domove.
pub fn aplikacia(j: Jazyk, a: Aplikacia) -> &'static str {
    use Jazyk::*;
    match (a, j) {
        (Aplikacia::Lyra, _) => "LÝRA",
        (Aplikacia::ZivaTv, Cestina | Slovencina) => "Živá TV",
        (Aplikacia::ZivaTv, Anglictina) => "Live TV",
        (Aplikacia::Fotografie, Cestina | Slovencina) => "Fotografie",
        (Aplikacia::Fotografie, Anglictina) => "Photos",
        (Aplikacia::Subory, Cestina) => "Soubory",
        (Aplikacia::Subory, Slovencina) => "Súbory",
        (Aplikacia::Subory, Anglictina) => "Files",
        (Aplikacia::WebovyPrehliadac, _) => "Web",
        (Aplikacia::MedialnyServer, Cestina | Slovencina) => "Server médií",
        (Aplikacia::MedialnyServer, Anglictina) => "Media server",
        (Aplikacia::Doplnok, Cestina) => "Doplněk",
        (Aplikacia::Doplnok, Slovencina) => "Doplnok",
        (Aplikacia::Doplnok, Anglictina) => "Add-on",
        (Aplikacia::Nastavenia, Cestina) => "Nastavení",
        (Aplikacia::Nastavenia, Slovencina) => "Nastavenia",
        (Aplikacia::Nastavenia, Anglictina) => "Settings",
        (Aplikacia::StavKrabicky, Cestina | Slovencina) => "Stav krabičky",
        (Aplikacia::StavKrabicky, Anglictina) => "Box status",
        (Aplikacia::Aktualizacie, Cestina) => "Aktualizace",
        (Aplikacia::Aktualizacie, Slovencina) => "Aktualizácie",
        (Aplikacia::Aktualizacie, Anglictina) => "Updates",
        (Aplikacia::UsbKluc, Cestina) => "USB klíč",
        (Aplikacia::UsbKluc, Slovencina) => "USB kľúč",
        (Aplikacia::UsbKluc, Anglictina) => "USB stick",
        (Aplikacia::Karta, Cestina | Slovencina) => "Karta",
        (Aplikacia::Karta, Anglictina) => "SD card",
        (Aplikacia::DomacaSiet, Cestina) => "Domácí síť",
        (Aplikacia::DomacaSiet, Slovencina) => "Domáca sieť",
        (Aplikacia::DomacaSiet, Anglictina) => "Network",
        (Aplikacia::Stiahnute, Cestina) => "Staženo",
        (Aplikacia::Stiahnute, Slovencina) => "Stiahnuté",
        (Aplikacia::Stiahnute, Anglictina) => "Downloads",
        (Aplikacia::Vypnut, Cestina) => "Vypnout",
        (Aplikacia::Vypnut, Slovencina) => "Vypnúť",
        (Aplikacia::Vypnut, Anglictina) => "Power off",
        (Aplikacia::VsetkyAplikacie, Cestina) => "Všechny",
        (Aplikacia::VsetkyAplikacie, Slovencina) => "Všetky",
        (Aplikacia::VsetkyAplikacie, Anglictina) => "All apps",
    }
}

/// Stav počasia slovom.
pub fn stav_pocasia(j: Jazyk, s: StavPocasia) -> &'static str {
    use Jazyk::*;
    use StavPocasia::*;
    match (s, j) {
        (Jasno, Cestina | Slovencina) => "jasno",
        (Jasno, Anglictina) => "clear",
        (Polojasno, Cestina | Slovencina) => "polojasno",
        (Polojasno, Anglictina) => "partly cloudy",
        (Zamracene, Cestina) => "zataženo",
        (Zamracene, Slovencina) => "zamračené",
        (Zamracene, Anglictina) => "cloudy",
        (Hmla, Cestina) => "mlha",
        (Hmla, Slovencina) => "hmla",
        (Hmla, Anglictina) => "fog",
        (Dazd, Cestina) => "déšť",
        (Dazd, Slovencina) => "dážď",
        (Dazd, Anglictina) => "rain",
        (Sneh, Cestina) => "sníh",
        (Sneh, Slovencina) => "sneh",
        (Sneh, Anglictina) => "snow",
        (Burka, Cestina) => "bouřka",
        (Burka, Slovencina) => "búrka",
        (Burka, Anglictina) => "thunderstorm",
    }
}

const DNI_CS: [&str; 7] = ["pondělí", "úterý", "středa", "čtvrtek", "pátek", "sobota", "neděle"];
const DNI_SK: [&str; 7] = ["pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa"];
const DNI_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DNI_KRATKO_CS: [&str; 7] = ["po", "út", "st", "čt", "pá", "so", "ne"];
const DNI_KRATKO_SK: [&str; 7] = ["po", "ut", "st", "št", "pi", "so", "ne"];
const DNI_KRATKO_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MESIACE_CS: [&str; 12] = [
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
];
const MESIACE_SK: [&str; 12] = [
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
const MESIACE_EN: [&str; 12] = [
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
];

fn den_index(d: u8) -> usize {
    (d.clamp(1, 7) - 1) as usize
}

/// Skratka dňa v týždni (1 = pondelok … 7 = nedeľa).
pub fn den_kratko(j: Jazyk, den_v_tyzdni: u8) -> &'static str {
    let i = den_index(den_v_tyzdni);
    match j {
        Jazyk::Cestina => DNI_KRATKO_CS[i],
        Jazyk::Slovencina => DNI_KRATKO_SK[i],
        Jazyk::Anglictina => DNI_KRATKO_EN[i],
    }
}

/// Dátum na Domove bez roka: „pondělí 30. listopadu“, „pondelok 30. novembra“, „Monday 30 November“.
pub fn datum(j: Jazyk, d: Datum) -> String {
    let (i, m) = (den_index(d.den_v_tyzdni), (d.mesiac.clamp(1, 12) - 1) as usize);
    match j {
        Jazyk::Cestina => format!("{} {}. {}", DNI_CS[i], d.den, MESIACE_CS[m]),
        Jazyk::Slovencina => format!("{} {}. {}", DNI_SK[i], d.den, MESIACE_SK[m]),
        Jazyk::Anglictina => format!("{} {} {}", DNI_EN[i], d.den, MESIACE_EN[m]),
    }
}

/// Riadok menín: prvá skupina bez krajiny, ďalšie s krajinou („Svátek: Ondřej · SK Ondrej, Andrej“). Poradie
/// a anglické podoby mien určí systém (kalendár mien, lokalizácia); `None`, ak nie sú žiadne mená.
pub fn meniny(j: Jazyk, m: &[Meniny]) -> Option<String> {
    let mut casti = m.iter().filter(|s| !s.mena.is_empty());
    let prva = casti.next()?;
    let mut s = format!("{} {}", text(j, Text::Meniny), prva.mena.join(", "));
    for c in casti {
        s.push_str(&format!(" · {} {}", c.krajina, c.mena.join(", ")));
    }
    Some(s)
}

/// Teplota „2 °C“ (spojovník namiesto znamienka mínus, kým ho písmo STONKA nemá – úloha C3).
pub fn teplota(c: i16) -> String {
    format!("{c} °C")
}

/// Predpoveď „4°/1°“.
pub fn teploty(max: i16, min: i16) -> String {
    format!("{max}°/{min}°")
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kazdy_text_je_v_kazdom_jazyku() {
        for j in Jazyk::VSETKY {
            for t in Text::VSETKY {
                assert!(!text(j, t).trim().is_empty(), "{t:?} {j:?}");
            }
            for a in orchidea_vzhlad::ikony_aplikacii::VSETKY {
                assert!(!aplikacia(j, a).is_empty(), "{a:?} {j:?}");
            }
            for s in StavPocasia::VSETKY {
                assert!(!stav_pocasia(j, s).is_empty());
            }
        }
        // slovenské mená aplikácií sú tie isté ako v návrhu (vzhlad)
        for a in orchidea_vzhlad::ikony_aplikacii::VSETKY {
            assert_eq!(aplikacia(Jazyk::Slovencina, a), a.meno());
        }
    }

    #[test]
    fn datum_a_meniny() {
        let d = Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 };
        assert_eq!(datum(Jazyk::Cestina, d), "pondělí 30. listopadu");
        assert_eq!(datum(Jazyk::Slovencina, d), "pondelok 30. novembra");
        assert_eq!(datum(Jazyk::Anglictina, d), "Monday 30 November");
        let m = |k: &str, v: &[&str]| Meniny {
            krajina: k.into(),
            mena: v.iter().map(|s| s.to_string()).collect(),
        };
        let cs = [m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])];
        assert_eq!(meniny(Jazyk::Cestina, &cs).unwrap(), "Svátek: Ondřej · SK Ondrej, Andrej");
        assert_eq!(
            meniny(Jazyk::Anglictina, &[m("", &["Andrew (Ondřej)"])]).unwrap(),
            "Name day: Andrew (Ondřej)"
        );
        assert_eq!(meniny(Jazyk::Slovencina, &[]), None);
        assert_eq!(den_kratko(Jazyk::Cestina, 2), "út");
        assert_eq!(teploty(4, -1), "4°/-1°");
    }
}
