//! Ukážkové údaje domovskej obrazovky TV (vymyslené – skutočné dodá systém: čas zo siete, meniny z kalendára mien,
//! počasie, rozpozerané filmy, zdroje). Spoločné pre obrázky návrhu (`examples/navrh.rs`) a skúšky.

#![allow(dead_code)]

use crate::obrazky::plagat;
use orchidea_tv::pocasie::KrajObce;
use orchidea_tv::texty::Jazyk;
use orchidea_tv::udalosti::{
    Cas, Datum, DenPredpovede, DruhZdroja, Meniny, Pocasie, Pokracovanie, StavPocasia, UdajeDomova,
};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;

fn meniny(j: Jazyk) -> Vec<Meniny> {
    let m =
        |k: &str, v: &[&str]| Meniny { krajina: k.into(), mena: v.iter().map(|s| s.to_string()).collect() };
    match j {
        Jazyk::Cestina => vec![m("CZ", &["Ondřej"]), m("SK", &["Ondrej", "Andrej"])],
        Jazyk::Slovencina => vec![m("SK", &["Ondrej", "Andrej"]), m("CZ", &["Ondřej"])],
        Jazyk::Anglictina => vec![m("", &["Andrew (Ondřej)"])],
    }
}

/// Údaje Domova v jazyku `j`; náhľady filmov v mierke `mierka` (rozmery najväčšej karty).
pub fn udaje(j: Jazyk, s_pocasim: bool, mierka: f32) -> UdajeDomova {
    let filmy = [("Svetlo nad jazerom", 0.64), ("Mestá v daždi", 0.42), ("Polárna noc", 0.81)];
    let (w, h) = ((532.0 * 1.05 * mierka) as usize, (300.0 * 1.05 * mierka) as usize);
    let pokracovanie = filmy
        .iter()
        .enumerate()
        .map(|(i, (n, p))| {
            let o = plagat(i + 1, w, h, "");
            Pokracovanie {
                nazov: n.to_string(),
                postup: *p,
                zostava_s: 2400,
                nahlad: Some((o.body, o.w, o.h)),
            }
        })
        .collect();
    let den = |d, stav, max, min| DenPredpovede { den_v_tyzdni: d, stav, max_c: max, min_c: min };
    UdajeDomova {
        cas: Cas { hodina: 20, minuta: 45 },
        datum: Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
        meniny: meniny(j),
        pocasie: s_pocasim.then(|| Pocasie {
            obec: "Bratislava".into(),
            teplota_c: 2,
            stav: StavPocasia::Zamracene,
            predpoved: vec![
                den(2, StavPocasia::Jasno, 4, 1),
                den(3, StavPocasia::Polojasno, 6, 2),
                den(4, StavPocasia::Dazd, 5, 3),
            ],
        }),
        pokracovanie,
        zdroje: DruhZdroja::VSETKY.iter().map(|d| (*d, *d != DruhZdroja::Karta)).collect(),
        aplikacie: vec![
            Aplikacia::Lyra,
            Aplikacia::ZivaTv,
            Aplikacia::Fotografie,
            Aplikacia::MedialnyServer,
            Aplikacia::WebovyPrehliadac,
            Aplikacia::Subory,
        ],
    }
}

/// Kraje a obce pre okno prvého spustenia Počasia (miestny zoznam v krabičke – ukážka, skutočný dodá systém).
pub fn kraje() -> Vec<KrajObce> {
    let k =
        |n: &str, o: &[&str]| KrajObce { kraj: n.into(), obce: o.iter().map(|s| s.to_string()).collect() };
    vec![
        k(
            "Bratislavský",
            &["Bratislava", "Bernolákovo", "Malacky", "Pezinok", "Senec", "Stupava", "Svätý Jur", "Modra"],
        ),
        k("Trnavský", &["Trnava", "Hlohovec", "Piešťany", "Senica", "Skalica"]),
        k("Trenčiansky", &["Trenčín", "Nové Mesto nad Váhom", "Prievidza", "Púchov"]),
        k("Nitriansky", &["Nitra", "Komárno", "Levice", "Nové Zámky"]),
        k("Žilinský", &["Žilina", "Martin", "Liptovský Mikuláš", "Ružomberok"]),
        k("Banskobystrický", &["Banská Bystrica", "Zvolen", "Lučenec"]),
        k("Prešovský", &["Prešov", "Poprad", "Bardejov"]),
        k("Košický", &["Košice", "Michalovce", "Spišská Nová Ves"]),
    ]
}
