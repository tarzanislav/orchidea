//! **Slovník druhov a žánrov** – tie isté slová čítajú kategórie programu EPG (slovensky, česky, poľsky,
//! maďarsky, nemecky, anglicky) aj požiadavku diváka. Slovo sa porovnáva po [`crate::text::hladkaj`] celé;
//! vzor `xyz*` znamená „začína sa `xyz` a pokračuje písmenami alebo číslicami ASCII“ ([`sedi_vzor`]).
//! Zoznam slov zodpovedá vzorom Večernice (`texty.json`, `velky-vysledky.json`).

use crate::model::Druh;
use crate::text::hladkaj;

/// Slovo zodpovedá vzoru? `*` = ľubovoľne veľa znakov `[a-z0-9_]`, ostatné znaky doslova.
pub fn sedi_vzor(vzor: &str, slovo: &str) -> bool {
    fn s(v: &[u8], w: &[u8]) -> bool {
        match v.split_first() {
            None => w.is_empty(),
            Some((b'*', zvysok)) => {
                let mut i = 0;
                loop {
                    if s(zvysok, &w[i..]) {
                        return true;
                    }
                    match w.get(i) {
                        Some(c) if c.is_ascii_alphanumeric() || *c == b'_' => i += 1,
                        _ => return false,
                    }
                }
            }
            Some((c, zvysok)) => w.first() == Some(c) && s(zvysok, &w[1..]),
        }
    }
    s(vzor.as_bytes(), slovo.as_bytes())
}

/// Zodpovedá slovo niektorému vzoru zo zoznamu?
pub fn sedi(vzory: &[&str], slovo: &str) -> bool {
    vzory.iter().any(|v| sedi_vzor(v, slovo))
}

/// Slová druhov (poradie modelu).
pub const DRUHY: [(Druh, &[&str]); 8] = [
    (
        Druh::Film,
        &[
            "film",
            "filmy",
            "filmu",
            "filmov",
            "filmova",
            "filmek",
            "movie",
            "movies",
            "spielfilm",
            "jatekfilm",
        ],
    ),
    (
        Druh::Serial,
        &[
            "serial",
            "serialy",
            "serialu",
            "serialov",
            "seriala",
            "series",
            "serie",
            "sitcom",
            "sitcomy",
            "sitcomu",
            "sorozat",
            "telenovel*",
        ],
    ),
    (
        Druh::Sport,
        &[
            "sport*",
            "hokej*",
            "futbal*",
            "fotbal*",
            "tenis*",
            "cyklistik*",
            "biatlon*",
            "lyzovani*",
            "pilka",
            "labdarugas",
        ],
    ),
    (
        Druh::Dokument,
        &[
            "dokument*",
            "documentar*",
            "dokumentalny",
            "priroda",
            "prirodopis*",
            "cestopis*",
            "publicistik*",
            "ismeretterjeszto",
            "nature",
            "science",
        ],
    ),
    (
        Druh::Deti,
        &[
            "deti",
            "detsk*",
            "rozpravk*",
            "pohadk*",
            "kinder*",
            "children*",
            "kids",
            "dziec*",
            "bajk*",
            "gyerek*",
            "mese*",
        ],
    ),
    (
        Druh::Spravy,
        &[
            "sprav",
            "spravy",
            "spravach",
            "spravam",
            "spravami",
            "spravodajstv*",
            "zprav",
            "zpravy",
            "zpravach",
            "zpravodajstvi",
            "news",
            "nachrichten",
            "wiadomosci",
            "hirek",
            "hirado",
            "pocasie",
            "pocasi",
        ],
    ),
    (
        Druh::Zabava,
        &[
            "zabav*",
            "sou",
            "show",
            "sutaz*",
            "soutez*",
            "reality",
            "talkshow",
            "rozrywk*",
            "szorakoztato",
            "unterhaltung",
            "entertainment",
            "varenie",
            "vareni",
        ],
    ),
    (
        Druh::Kultura,
        &[
            "kultur*", "hudb*", "hudobn*", "hudebni", "koncert*", "divadl*", "opera", "balet", "music",
            "musik", "muzyka", "zene", "umeni*",
        ],
    ),
];

/// Žánre: (identifikátor, názov, slová).
pub const ZANRE: [(&str, &str, &[&str]); 21] = [
    ("krimi", "Krimi", &["krimi*", "crime", "detektiv*", "kryminal*", "bunugyi"]),
    (
        "komedia",
        "Komédia",
        &[
            "komedi*", "comedy", "vesel*", "vtipn*", "humor*", "komodie", "vigjatek", "smiesn*", "smiech*",
            "zasmia*",
        ],
    ),
    (
        "drama",
        "Dráma",
        &[
            "dram",
            "drama",
            "dramy",
            "dramu",
            "drame",
            "dramou",
            "dramam",
            "dramach",
            "dramami",
            "dramatick*",
            "dramat",
        ],
    ),
    ("scifi", "Sci-fi", &["sci-fi", "scifi", "science-fiction", "vesmir*"]),
    ("fantasy", "Fantasy", &["fantasy", "fantastick*", "fantazi*"]),
    ("horor", "Horor", &["horor*", "horror", "strasideln*"]),
    ("triler", "Triler", &["triler*", "thriller*", "napinav*", "napinak*"]),
    ("akcny", "Akčný", &["akcn*", "akcia", "action", "akcj*"]),
    ("romanticky", "Romantický", &["romantick*", "romant*", "lask*", "liebesfilm"]),
    ("animovany", "Animovaný", &["animovan*", "animati*", "kreslen*", "anime"]),
    ("historicky", "Historický", &["histori*", "history", "dejin*"]),
    ("vojnovy", "Vojnový", &["vojn*", "valecn*", "valk*", "war", "wojenn*"]),
    ("western", "Western", &["western*", "kovbojk*"]),
    ("dobrodruzny", "Dobrodružný", &["dobrodruz*", "adventure", "przygod*", "kaland*"]),
    ("rodinny", "Rodinný", &["rodinn*", "family", "familijn*"]),
    ("biografia", "Biografia", &["biograf*", "zivotopis*", "biograph*", "biopic", "eletrajz*"]),
    (
        "umenie",
        "Umelecké",
        &[
            "umeni*",
            "umeleck*",
            "art",
            "arts",
            "artov*",
            "klubov*",
            "arthouse",
            "kunst",
            "sztuka",
            "muveszet*",
            "vytvarn*",
        ],
    ),
    (
        "rozpravka",
        "Rozprávka",
        &["rozpravk*", "pohadk*", "fairy", "fairytale", "fairytales", "bajk*", "mese*", "marchen*"],
    ),
    ("cestopis", "Cestopis", &["cestopis*", "cestovan*", "travel", "podroz*", "utazas*", "reise*"]),
    ("veda", "Veda", &["veda", "vede", "vedeck*", "science", "nauka", "naukow*", "tudomany*", "wissen*"]),
    ("priroda", "Príroda", &["prirod*", "zvierat*", "zvirat*", "nature"]),
];

/// Slová textu kategórie: po [`hladkaj`] úseky `[a-z0-9-]`.
pub fn slova(t: &str) -> Vec<String> {
    hladkaj(t)
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Žánre z ľubovoľných textov kategórií (každý raz, v poradí nájdenia).
pub fn najdi_zanre(kategorie: &[String]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for k in kategorie {
        for s in slova(k) {
            for (id, _, vzory) in ZANRE {
                if sedi(vzory, &s) && !v.iter().any(|x| x == id) {
                    v.push(id.to_string());
                }
            }
        }
    }
    v
}

/// Žánre hraných diel: krátke bez čísla časti býva seriál, dlhé film.
const HRANE: [&str; 12] = [
    "krimi",
    "komedia",
    "drama",
    "scifi",
    "fantasy",
    "horor",
    "triler",
    "akcny",
    "romanticky",
    "western",
    "dobrodruzny",
    "vojnovy",
];

/// Druh relácie z kategórií, dĺžky (minúty) a toho, či má číslo časti. Pri zhode viacerých má prednosť presnejší.
pub fn najdi_druh(kategorie: &[String], minuty: f64, ma_cast: bool) -> Druh {
    let mut n: Vec<Druh> = Vec::new();
    for k in kategorie {
        for s in slova(k) {
            for (d, vzory) in DRUHY {
                if sedi(vzory, &s) && !n.contains(&d) {
                    n.push(d);
                }
            }
        }
    }
    for d in [Druh::Deti, Druh::Sport, Druh::Spravy, Druh::Dokument] {
        if n.contains(&d) {
            return d;
        }
    }
    if n.contains(&Druh::Serial) || (ma_cast && !n.contains(&Druh::Zabava)) {
        return Druh::Serial;
    }
    for d in [Druh::Film, Druh::Kultura, Druh::Zabava] {
        if n.contains(&d) {
            return d;
        }
    }
    let zanre = najdi_zanre(kategorie);
    if zanre.is_empty() {
        Druh::Zabava
    } else if minuty >= 75.0 {
        Druh::Film
    } else if zanre.iter().any(|z| HRANE.contains(&z.as_str())) {
        Druh::Serial
    } else {
        Druh::Zabava
    }
}

/// Názov žánru na obrazovku (neznámy = identifikátor).
pub fn nazov_zanru(id: &str) -> &str {
    ZANRE.iter().find(|z| z.0 == id).map_or(id, |z| z.1)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn vzory() {
        assert!(sedi_vzor("sport*", "sportove"));
        assert!(sedi_vzor("sport*", "sport"));
        assert!(!sedi_vzor("sport*", "sport-x"));
        assert!(sedi_vzor("slovensk* republika", "slovenska republika"));
        assert!(!sedi_vzor("film", "filmy"));
    }
}
