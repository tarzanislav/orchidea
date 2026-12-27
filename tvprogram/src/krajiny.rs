//! **Krajina výroby** – kód krajiny z názvu alebo skratky ([`kod_krajiny`], [`najdi_krajiny`]), krajina a rok zo
//! začiatku opisu ([`vyroba_z_opisu`]) a produkcia krajiny ([`je_produkcia`]). `CS` je Československo.
//!
//! Programy uvádzajú krajinu rôzne: samostatným údajom („Slovensko“), alebo len na začiatku opisu („Rozprávka
//! SR (1999)“, „Československý film (1976)“, „1999, USA“). Vo vnútri deja sa nehľadá – tam by išlo o náhodu.
//! Správanie overujú vzory Večernice `texty.json` a `temy.json`.

use crate::model::Relacia;
use crate::slovnik::sedi;
use crate::text::hladkaj;

/// Krajiny: (kód, názov, vzory po [`hladkaj`] – `*` = pokračovanie písmenami, pozri [`crate::slovnik::sedi_vzor`]).
const KRAJINY: [(&str, &str, &[&str]); 31] = [
    (
        "CS",
        "Československo",
        &[
            "cssr",
            "csr",
            "csfr",
            "cs",
            "xc",
            "csk",
            "cshh",
            "ceskoslovensk*",
            "czechoslovak*",
            "tschechoslowak*",
            "czechoslowac*",
            "csehszlovak*",
        ],
    ),
    (
        "SK",
        "Slovensko",
        &[
            "sr",
            "sk",
            "svk",
            "slovensk*",
            "slovensk* republika",
            "slovak*",
            "slovak* republic",
            "slowak*",
            "slowacja",
            "szlovak*",
        ],
    ),
    (
        "CZ",
        "Česko",
        &[
            "cr",
            "cz",
            "cze",
            "cesk*",
            "cesk* republika",
            "czech*",
            "czech* republic",
            "tschech*",
            "czechy",
            "csehorszag",
        ],
    ),
    ("PL", "Poľsko", &["pl", "pol", "polsk*", "poland", "polen", "lengyel*"]),
    ("HU", "Maďarsko", &["hu", "hun", "madarsk*", "hungary", "ungarn", "wegry", "magyar*"]),
    (
        "US",
        "USA",
        &[
            "us",
            "usa",
            "spojene staty",
            "spojene staty americke",
            "united states",
            "united states of america",
            "vereinigte staaten",
            "stany zjednoczone",
            "americk*",
        ],
    ),
    (
        "GB",
        "Veľká Británia",
        &[
            "gb",
            "gbr",
            "uk",
            "vb",
            "velka britania",
            "velka britanie",
            "united kingdom",
            "great britain",
            "england",
            "anglia",
            "anglie",
            "wielka brytania",
            "grossbritannien",
            "britsk*",
        ],
    ),
    (
        "DE",
        "Nemecko",
        &["de", "deu", "ger", "srn", "nsr", "nemeck*", "germany", "deutschland", "niemcy", "west germany"],
    ),
    ("DD", "NDR", &["dd", "ndr", "ddr", "east germany"]),
    (
        "FR",
        "Francúzsko",
        &["fr", "fra", "francuzsk*", "francie", "france", "francousk*", "frankreich", "francja"],
    ),
    (
        "IT",
        "Taliansko",
        &["it", "ita", "taliansk*", "italie", "italia", "italsk*", "italy", "italien", "wlochy"],
    ),
    ("AT", "Rakúsko", &["at", "aut", "rakusk*", "austria", "osterreich"]),
    ("ES", "Španielsko", &["es", "esp", "spanielsk*", "spanelsk*", "spain", "spanien", "hiszpania"]),
    ("SU", "ZSSR", &["su", "zssr", "sssr", "ussr", "soviet union", "sovietsk*", "sovetsk*"]),
    ("RU", "Rusko", &["ru", "rus", "rusko*", "ruska*", "rusky*", "ruske*", "russia"]),
    ("CA", "Kanada", &["ca", "can", "kanad*", "canada"]),
    ("AU", "Austrália", &["au", "aus", "australi*", "australsk*"]),
    ("JP", "Japonsko", &["jp", "jpn", "japonsk*", "japan"]),
    ("KR", "Južná Kórea", &["kr", "kor", "juzna korea", "jizni korea", "korejsk*", "south korea"]),
    ("SE", "Švédsko", &["se", "swe", "svedsk*", "sweden"]),
    ("DK", "Dánsko", &["dk", "dnk", "dansk*", "denmark"]),
    ("NO", "Nórsko", &["no", "nor", "norsk*", "norway"]),
    ("FI", "Fínsko", &["fi", "fin", "finsk*", "finland"]),
    ("BE", "Belgicko", &["be", "bel", "belgick*", "belgie", "belgia", "belgium"]),
    ("NL", "Holandsko", &["nl", "nld", "holandsk*", "nizozemsk*", "netherlands"]),
    ("CH", "Švajčiarsko", &["ch", "che", "svajciarsk*", "svycarsk*", "switzerland"]),
    ("IE", "Írsko", &["ie", "irl", "irsk*", "ireland"]),
    ("UA", "Ukrajina", &["ua", "ukr", "ukrajin*", "ukraine"]),
    ("YU", "Juhoslávia", &["yu", "yug", "juhoslav*", "jugoslav*", "yugoslavia"]),
    ("IN", "India", &["ind", "india", "indie", "indick*"]),
    ("CN", "Čína", &["cn", "chn", "cina", "cine", "cinsk*", "china"]),
];

/// Názov krajiny podľa kódu (neznámy kód ostane).
pub fn nazov_krajiny(kod: &str) -> &str {
    KRAJINY.iter().find(|k| k.0 == kod).map_or(kod, |k| k.1)
}

/// Kód krajiny z názvu alebo skratky; neznáma skratka z 2–3 veľkých písmen ostane tak, ako je.
pub fn kod_krajiny(text: &str) -> Option<String> {
    let t: String = hladkaj(text).chars().filter(|c| !matches!(c, '.' | '(' | ')')).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return None;
    }
    if let Some(k) = KRAJINY.iter().find(|k| sedi(k.2, &t)) {
        return Some(k.0.to_string());
    }
    let p = text.trim();
    (matches!(p.len(), 2 | 3) && p.bytes().all(|b| b.is_ascii_uppercase())).then(|| p.to_string())
}

/// Rozdelí text zoznamu krajín: `,` `/` `;` `|` `&` `+` (s medzerami okolo) alebo pomlčka s medzerou z oboch strán.
fn casti(t: &str) -> Vec<String> {
    let z: Vec<char> = t.chars().collect();
    let mut v = Vec::new();
    let mut cast = String::new();
    let mut i = 0;
    while i < z.len() {
        let c = z[i];
        if matches!(c, ',' | '/' | ';' | '|' | '&' | '+') {
            v.push(std::mem::take(&mut cast).trim_end().to_string());
            i += 1;
            while i < z.len() && z[i].is_whitespace() {
                i += 1;
            }
            continue;
        }
        if c.is_whitespace() {
            let mut j = i;
            while j < z.len() && z[j].is_whitespace() {
                j += 1;
            }
            if j < z.len() && matches!(z[j], '-' | '–') && z.get(j + 1).is_some_and(|c| c.is_whitespace()) {
                v.push(std::mem::take(&mut cast));
                i = j + 1;
                while i < z.len() && z[i].is_whitespace() {
                    i += 1;
                }
                continue;
            }
        }
        cast.push(c);
        i += 1;
    }
    v.push(cast);
    v
}

/// Kódy krajín z textov (každý raz, v poradí).
pub fn najdi_krajiny<S: AsRef<str>>(texty: &[S]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for t in texty {
        for c in casti(t.as_ref()) {
            if let Some(k) = kod_krajiny(&c)
                && !v.contains(&k)
            {
                v.push(k);
            }
        }
    }
    v
}

// ------------------------------------------------------------------------------------------ opis

const SKRATKY: [&str; 12] =
    ["ČSSR", "ČSFR", "ČSR", "SR", "ČR", "USA", "VB", "SRN", "NSR", "NDR", "ZSSR", "SSSR"];
const MENA: [&str; 34] = [
    "Československo",
    "Slovensko",
    "Slovenská republika",
    "Česko",
    "Česká republika",
    "Veľká Británia",
    "Velká Británie",
    "Nemecko",
    "Německo",
    "Francúzsko",
    "Francie",
    "Taliansko",
    "Itálie",
    "Poľsko",
    "Polsko",
    "Maďarsko",
    "Rakúsko",
    "Rakousko",
    "Španielsko",
    "Španělsko",
    "Rusko",
    "Kanada",
    "Austrália",
    "Austrálie",
    "Japonsko",
    "Švédsko",
    "Dánsko",
    "Nórsko",
    "Norsko",
    "Belgicko",
    "Belgie",
    "Írsko",
    "Irsko",
    "Ukrajina",
];
/// Začiatky slov druhu diela za prídavným menom krajiny („Slovenský **film**“).
const DIELA: [&str; 22] = [
    "film",
    "komédi",
    "komedi",
    "drám",
    "dram",
    "seriál",
    "minisér",
    "rozprávk",
    "pohádk",
    "krimi",
    "detektív",
    "thriller",
    "triler",
    "horor",
    "western",
    "muzikál",
    "dokument",
    "životopis",
    "poviedk",
    "povídk",
    "inscenác",
    "inscenac",
];

fn pismeno_cislo(z: &[char], i: usize) -> bool {
    z.get(i).is_some_and(|c| c.is_alphabetic() || c.is_ascii_digit())
}

fn zacina(z: &[char], i: usize, s: &str) -> bool {
    (i..).zip(s.chars()).all(|(k, c)| z.get(k) == Some(&c))
}

fn zacina_male(z: &[char], i: usize, s: &str) -> bool {
    let mut k = i;
    for c in s.chars() {
        match z.get(k) {
            Some(x) if x.to_lowercase().eq(c.to_lowercase()) => k += 1,
            _ => return false,
        }
    }
    true
}

/// Konce jednej krajiny (skratka alebo meno) od pozície `i` v poradí vzorov.
fn jedna(z: &[char], i: usize) -> Vec<usize> {
    SKRATKY.iter().chain(MENA.iter()).filter(|s| zacina(z, i, s)).map(|s| i + s.chars().count()).collect()
}

fn medzery(z: &[char], mut i: usize) -> usize {
    while z.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    i
}

/// Konce zoznamu krajín (krajina, ďalej `/ , – -` a krajina) od `i`; dlhšie skôr (lakomé opakovanie).
fn viac(z: &[char], i: usize) -> Vec<usize> {
    fn opakuj(z: &[char], e: usize, v: &mut Vec<usize>) {
        let s = medzery(z, e);
        if z.get(s).is_some_and(|c| matches!(c, '/' | ',' | '–' | '-')) {
            let s = medzery(z, s + 1);
            for e2 in jedna(z, s) {
                opakuj(z, e2, v);
            }
        }
        v.push(e);
    }
    let mut v = Vec::new();
    for e in jedna(z, i) {
        opakuj(z, e, &mut v);
    }
    v
}

/// Rok 19xx alebo 20xx od pozície `i`, za ktorým nie je písmeno ani číslica.
fn rok_na(z: &[char], i: usize) -> Option<i32> {
    let s: String = z.get(i..i + 4)?.iter().collect();
    let ok = s.bytes().all(|b| b.is_ascii_digit()) && (s.starts_with("19") || s.starts_with("20"));
    (ok && !pismeno_cislo(z, i + 4)).then(|| s.parse().ok()).flatten()
}

fn text(z: &[char], od: usize, do_: usize) -> String {
    z[od..do_].iter().collect()
}

/// „Slovensko, 1995“, „ČSSR 1968“: krajina a za ňou rok.
fn s_rokom(z: &[char]) -> Option<(Vec<String>, i32)> {
    for i in 0..z.len() {
        if i > 0 && pismeno_cislo(z, i - 1) {
            continue;
        }
        for e in viac(z, i) {
            if pismeno_cislo(z, e) {
                continue;
            }
            let mut k = medzery(z, e);
            while z.get(k).is_some_and(|c| matches!(c, ',' | '(')) {
                k += 1;
            }
            k = medzery(z, k);
            if let Some(r) = rok_na(z, k) {
                return Some((najdi_krajiny(&[text(z, i, e)]), r));
            }
        }
    }
    None
}

/// „1999, USA“: rok a za ním krajina.
fn po_roku(z: &[char]) -> Option<(Vec<String>, i32)> {
    for i in 0..z.len() {
        if (i > 0 && pismeno_cislo(z, i - 1)) || !(zacina(z, i, "19") || zacina(z, i, "20")) {
            continue;
        }
        let Some(r) = z.get(i..i + 4).filter(|s| s.iter().all(char::is_ascii_digit)) else { continue };
        let r: i32 = r.iter().collect::<String>().parse().unwrap_or(0);
        let k = medzery(z, i + 4);
        if !z.get(k).is_some_and(|c| matches!(c, ',' | '/')) {
            continue;
        }
        let k = medzery(z, k + 1);
        if let Some(e) = viac(z, k).into_iter().find(|&e| !pismeno_cislo(z, e)) {
            return Some((najdi_krajiny(&[text(z, k, e)]), r));
        }
    }
    None
}

/// Slovo z písmen a pomlčiek od `i`, za ktorým je aspoň jedna medzera; vráti začiatok ďalšieho slova.
fn slovo_a_medzera(z: &[char], i: usize) -> Option<usize> {
    let mut k = i;
    while z.get(k).is_some_and(|c| c.is_alphabetic() || *c == '-') {
        k += 1;
    }
    (k > i && z.get(k).is_some_and(|c| c.is_whitespace())).then(|| medzery(z, k))
}

fn pismena(z: &[char], mut i: usize) -> usize {
    while z.get(i).is_some_and(|c| c.is_alphabetic()) {
        i += 1;
    }
    i
}

/// Prídavné meno krajiny na začiatku („Britsko-americký“): skupiny `…sko-`/`…cko-`, posledná `…ský`/`…cká` …
fn pridavne_meno(z: &[char]) -> Option<usize> {
    let koniec = z.iter().position(|c| c.is_whitespace())?;
    let slovo: String = z[..koniec].iter().collect::<String>().to_lowercase();
    let skupiny: Vec<&str> = slovo.split(['-', '–']).collect();
    let (posledna, ostatne) = skupiny.split_last()?;
    let dobra = |s: &str, koncovky: &[&str]| {
        s.chars().all(char::is_alphabetic)
            && koncovky.iter().any(|k| {
                s.strip_suffix(k).is_some_and(|zac| {
                    let mut c = zac.chars().rev();
                    matches!(c.next(), Some('s' | 'c')) && c.next().is_some()
                })
            })
    };
    let ok =
        ostatne.iter().all(|s| dobra(s, &["ko"])) && dobra(posledna, &["ký", "ká", "ké", "ky", "ka", "ke"]);
    ok.then_some(koniec)
}

/// „Československý film (1976)“, „Česká televízna rozprávka z roku 1983“.
fn pridavne(z: &[char]) -> Option<(usize, Option<i32>)> {
    let m1 = pridavne_meno(z)?;
    let mut zac = medzery(z, m1);
    for _ in 0..=2 {
        if let Some(d) = DIELA.iter().find(|d| zacina_male(z, zac, d)) {
            let po_diele = pismena(z, zac + d.chars().count());
            // nepovinné ďalšie slovo (nie „z “), oddeľovač a rok – v poradí prednosti vzoru
            let slovo = {
                let s = medzery(z, po_diele);
                let k = pismena(z, s);
                let z_medzerou = z.get(s) == Some(&'z') && z.get(s + 1).is_some_and(|c| c.is_whitespace());
                (s > po_diele && k > s && !z_medzerou).then_some(k)
            };
            for po_slove in slovo.into_iter().chain([po_diele]) {
                let mut odd = Vec::new();
                let mut k = medzery(z, po_slove);
                if z.get(k).is_some_and(|c| matches!(c, ',' | '(')) {
                    k = medzery(z, k + 1);
                    odd.push(k);
                }
                let s = medzery(z, po_slove);
                if s > po_slove && zacina(z, s, "z roku") {
                    let k = medzery(z, s + 6);
                    if k > s + 6 {
                        odd.push(k);
                    }
                }
                odd.push(po_slove);
                for k in odd {
                    if let Some(r) = rok_na(z, k) {
                        return Some((m1, Some(r)));
                    }
                    if !pismeno_cislo(z, k) {
                        return Some((m1, None));
                    }
                }
            }
        }
        zac = slovo_a_medzera(z, zac)?;
    }
    None
}

/// „Rozprávka SR (1999)“: skratka krajiny po 1–4 slovách na začiatku, za ňou zátvorka, bodka alebo čiarka.
fn na_zaciatku(z: &[char]) -> Option<String> {
    let mut zaciatky = Vec::new();
    let mut k = 0;
    while zaciatky.len() < 4 {
        match slovo_a_medzera(z, k) {
            Some(n) => {
                zaciatky.push(n);
                k = n;
            }
            None => break,
        }
    }
    for &i in zaciatky.iter().rev() {
        for s in SKRATKY {
            if zacina(z, i, s) {
                let k = medzery(z, i + s.chars().count());
                if z.get(k).is_some_and(|c| matches!(c, '(' | '.' | ',')) {
                    return Some(s.to_string());
                }
            }
        }
    }
    None
}

/// Krajina a rok zo začiatku opisu (prvých 160 znakov).
pub fn vyroba_z_opisu(opis: Option<&str>) -> (Vec<String>, Option<i32>) {
    let z: Vec<char> = opis.unwrap_or("").chars().take(160).collect();
    if let Some((k, r)) = s_rokom(&z) {
        return (k, Some(r));
    }
    if let Some((k, r)) = po_roku(&z) {
        return (k, Some(r));
    }
    let z80 = &z[..z.len().min(80)];
    let rok = (0..z80.len())
        .find_map(|i| (z80[i] == '(' && z80.get(i + 5) == Some(&')')).then(|| rok_na(z80, i + 1)).flatten());
    if let Some((m1, r)) = pridavne(&z) {
        let slova: Vec<String> = text(&z, 0, m1).split(['-', '–']).map(str::to_string).collect();
        let k = najdi_krajiny(&slova);
        if !k.is_empty() {
            return (k, r.or(rok));
        }
    }
    (najdi_krajiny(&[na_zaciatku(&z).unwrap_or_default()]), rok)
}

/// Československo zaniklo na konci roka 1992.
pub const KONIEC_CS: i32 = 1992;

/// Patrí relácia do produkcie krajiny `kod`? Rozhoduje prvá uvedená krajina (koprodukcia sa neráta všade). Do
/// československej tvorby patrí aj slovenské a české dielo do roku `cs_do`.
pub fn je_produkcia(r: &Relacia, kod: &str, cs_do: i32) -> bool {
    let Some(k) = r.krajiny.as_ref().filter(|k| !k.is_empty()) else { return false };
    let hlavna = k[0].as_str();
    if kod != "CS" {
        return hlavna == kod;
    }
    if r.rok.is_some_and(|rok| rok > cs_do) {
        return false;
    }
    k.iter().any(|x| x == "CS") || (r.rok.is_some() && (hlavna == "SK" || hlavna == "CZ"))
}
