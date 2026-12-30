//! **Názvy z TMDB** (H480) – pôvodný a anglický názov titulu pre priečinok knižnice (ako UNIVERSUM `TitleInfo`:
//! pôvodný názov latinkou, inak anglický s `[tmdbid-…]`).
//!
//! - **len s tokenom TMDB z Nastavení** (kľúč API v3 ide parametrom `api_key`, token na čítanie v4 poľom
//!   `Authorization: Bearer …`) – bez tokenu sa TMDB nevolá a meno sa vezme od poskytovateľa očistené od predpôn,
//! - **jedno krátke volanie na titul** (pri pôvodnom názve mimo latinky dve): s TMDB ID detail (`/movie/{id}`,
//!   `/tv/{id}`), inak hľadanie podľa názvu a roka (`/search/movie`, `/search/tv`) s českými názvami – program staníc
//!   uvádza titul po slovensky alebo česky; výsledok (aj „nenašlo sa“) sa pamätá v pamäti aplikácie
//!   (`pamat/tmdb-nazvy.txt`), takže ďalší diel toho istého seriálu už na server nejde,
//! - film s rokom: rovnaký názov (rok sa môže líšiť o 1 – výroba a premiéra), inak prvý titul s tým rokom; bez roka
//!   a pri seriáli (rok v programe je rok série, nie prvého dielu) len jediný výsledok alebo rovnaký názov – radšej
//!   meno od poskytovateľa ako cudzí titul,
//! - token ani adresa s ním nejdú do denníka, chýb ani pamäte (kľúč pamäte je len druh, názov a rok).

use crate::pamat::{riadok_textom, riadok_z_textu};
use lyra_stiahnutie::TitulKniznice;
use lyra_stiahnutie::kniznica::DruhTitulu;
use orchidea_media::json::{self, Json};
use std::path::Path;

/// Súbor pamäte názvov v priečinku `pamat`.
pub const SUBOR_PAMATE: &str = "tmdb-nazvy.txt";
/// Adresa API TMDB (verzia 3).
pub const API: &str = "https://api.themoviedb.org/3";
/// Najväčšia odpoveď API (bajty).
pub const NAJVIAC_ODPOVEDE: usize = 256 << 10;

/// Názvy titulu z TMDB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NazvyTmdb {
    pub id: u64,
    pub povodny: String,
    pub anglicky: Option<String>,
    pub rok: Option<u32>,
}

/// Prenos jednej požiadavky GET: (adresa, polia hlavičky) → telo odpovede 2xx, inak chyba (krátke slovo).
pub type PrenosTmdb<'a> = &'a mut dyn FnMut(&str, &[(&str, &str)]) -> Result<String, String>;

/// Token na čítanie v4 (JWT – tri časti oddelené bodkou, začína `eyJ`); inak kľúč API v3.
pub fn je_token_v4(token: &str) -> bool {
    let t = token.trim();
    t.starts_with("eyJ") && t.matches('.').count() == 2
}

/// Kódovanie hodnoty parametra adresy (RFC 3986 §2.1 – okrem nevyhradených znakov všetko `%XX`).
pub fn zakoduj(t: &str) -> String {
    let mut s = String::with_capacity(t.len() * 3);
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Cesta a dotaz požiadavky (bez tokenu): detail podľa ID alebo hľadanie podľa názvu a roka.
pub fn cesta(serial: bool, id: Option<u64>, nazov: &str, rok: Option<u32>) -> String {
    let druh = if serial { "tv" } else { "movie" };
    match id {
        Some(id) => format!("/{druh}/{id}?language=en-US"),
        None => {
            let mut c = format!("/search/{druh}?query={}&include_adult=false&language=cs-CZ", zakoduj(nazov));
            if let Some(r) = rok.filter(|_| !serial) {
                c.push_str(&format!("&year={r}"));
            }
            c
        }
    }
}

/// Adresa a pole `Authorization` pre token (v3 parametrom `api_key`, v4 poľom). Adresa aj pole nesú token –
/// nikdy do záznamu.
pub fn ziadost(token: &str, cesta: &str) -> (String, Option<String>) {
    let t = token.trim();
    if je_token_v4(t) {
        return (format!("{API}{cesta}"), Some(format!("Bearer {t}")));
    }
    (format!("{API}{cesta}&api_key={}", zakoduj(t)), None)
}

fn z_objektu(o: &Json, serial: bool) -> Option<NazvyTmdb> {
    let (nazov, povodny, datum) = if serial {
        ("name", "original_name", "first_air_date")
    } else {
        ("title", "original_title", "release_date")
    };
    let id = o.kluc("id")?.cele().filter(|&i| i > 0)?;
    let anglicky = o.kluc(nazov).and_then(Json::neprazdny_text);
    let povodny = o.kluc(povodny).and_then(Json::neprazdny_text).or_else(|| anglicky.clone())?;
    let rok = o
        .kluc(datum)
        .and_then(Json::text)
        .and_then(|d| d.get(..4).and_then(|r| r.parse().ok()))
        .filter(|r: &u32| (1870..=2200).contains(r));
    Some(NazvyTmdb { id, povodny, anglicky, rok })
}

/// Detail titulu (`/movie/{id}`, `/tv/{id}`).
pub fn rozober_detail(telo: &str, serial: bool) -> Option<NazvyTmdb> {
    z_objektu(&json::rozober(telo.as_bytes()).ok()?, serial)
}

fn rovnaky_nazov(a: &str, b: &str) -> bool {
    let n =
        |t: &str| lyra_iptv::bez_diakritiky(t).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    !n(a).is_empty() && n(a) == n(b)
}

/// Výsledok hľadania (pravidlá v hlavičke modulu); `anglicky` je tu názov v jazyku hľadania.
pub fn rozober_hladanie(telo: &str, serial: bool, nazov: &str, rok: Option<u32>) -> Option<NazvyTmdb> {
    let j = json::rozober(telo.as_bytes()).ok()?;
    let v: Vec<NazvyTmdb> =
        j.kluc("results")?.prvky().into_iter().filter_map(|o| z_objektu(o, serial)).collect();
    let rovnaky = |t: &&NazvyTmdb| {
        rovnaky_nazov(&t.povodny, nazov) || t.anglicky.as_deref().is_some_and(|a| rovnaky_nazov(a, nazov))
    };
    let najdeny = match rok.filter(|_| !serial) {
        Some(r) => v
            .iter()
            .find(|t| rovnaky(t) && t.rok == Some(r))
            .or_else(|| v.iter().find(|t| rovnaky(t) && t.rok.is_some_and(|x| x.abs_diff(r) == 1)))
            .or_else(|| v.iter().find(|t| t.rok == Some(r))),
        // séria nemôže byť staršia ako prvý diel seriálu
        None => v
            .iter()
            .find(|t| rovnaky(t) && rok.is_none_or(|r| t.rok.is_none_or(|x| x <= r)))
            .or_else(|| (v.len() == 1).then(|| &v[0])),
    };
    najdeny.cloned()
}

pub(crate) fn kluc_pamate(t: &TitulKniznice) -> String {
    let druh = if t.serial() { "tv" } else { "movie" };
    match t.tmdb {
        Some(id) => format!("{druh}:{id}"),
        None => {
            let (nazov, rok) = t.nazov_na_hladanie();
            let rok = rok.filter(|_| !t.serial());
            let n = lyra_iptv::bez_diakritiky(&nazov).split_whitespace().collect::<Vec<_>>().join(" ");
            format!("hladaj:{druh}:{n}:{}", rok.map_or(String::new(), |r| r.to_string()))
        }
    }
}

/// Zapamätaný výsledok: `Some(Some(…))` = známe názvy, `Some(None)` = už sa hľadalo a nenašlo, `None` = nevedno.
fn z_pamate(pamat: &Path, kluc: &str) -> Option<Option<NazvyTmdb>> {
    let t = std::fs::read_to_string(pamat.join(SUBOR_PAMATE)).ok()?;
    t.lines().map(riadok_z_textu).find(|r| r.first().map(String::as_str) == Some(kluc)).map(|r| {
        let id = r.get(1)?.parse().ok()?;
        let text = |i: usize| r.get(i).filter(|t| !t.is_empty()).cloned();
        Some(NazvyTmdb {
            id,
            povodny: text(2)?,
            anglicky: text(3),
            rok: text(4).and_then(|r| r.parse().ok()),
        })
    })
}

fn do_pamate(pamat: &Path, kluc: &str, n: Option<&NazvyTmdb>) {
    let r: Vec<String> = match n {
        Some(n) => vec![
            kluc.into(),
            n.id.to_string(),
            n.povodny.clone(),
            n.anglicky.clone().unwrap_or_default(),
            n.rok.map_or(String::new(), |r| r.to_string()),
        ],
        None => vec![kluc.into()],
    };
    let cesta = pamat.join(SUBOR_PAMATE);
    let mut t = std::fs::read_to_string(&cesta).unwrap_or_default();
    t.push_str(&riadok_textom(&r));
    t.push('\n');
    let _ = std::fs::create_dir_all(pamat);
    let _ = std::fs::write(&cesta, t);
}

/// Názvy titulu: z pamäte, inak jedno volanie TMDB (len s tokenom). Relácia z archívu sa nehľadá.
pub fn zisti(t: &TitulKniznice, token: &str, pamat: &Path, prenos: PrenosTmdb<'_>) -> Option<NazvyTmdb> {
    if t.druh == DruhTitulu::Relacia || token.trim().is_empty() {
        return None;
    }
    let kluc = kluc_pamate(t);
    if let Some(n) = z_pamate(pamat, &kluc) {
        return n;
    }
    let (nazov, rok) = t.nazov_na_hladanie();
    if t.tmdb.is_none() && nazov.trim().is_empty() {
        return None;
    }
    let (adresa, autorizacia) = ziadost(token, &cesta(t.serial(), t.tmdb, &nazov, rok));
    let polia: Vec<(&str, &str)> = autorizacia.as_deref().map(|a| ("Authorization", a)).into_iter().collect();
    // chyba siete sa nepamätá (nabudúce sa skúsi znova); odpoveď áno, aj „nenašlo sa“
    let telo = prenos(&adresa, &polia).ok()?;
    let n = match t.tmdb {
        Some(_) => rozober_detail(&telo, t.serial()),
        None => rozober_hladanie(&telo, t.serial(), &nazov, rok).map(|mut n| {
            // názov z hľadania je český; anglický treba len na priečinok titulu mimo latinky
            n.anglicky = None;
            if !lyra_stiahnutie::kniznica::je_latinka(&n.povodny) {
                let (adresa, _) = ziadost(token, &cesta(t.serial(), Some(n.id), "", None));
                let detail = prenos(&adresa, &polia).ok().and_then(|d| rozober_detail(&d, t.serial()));
                n.anglicky = detail.and_then(|d| d.anglicky);
            }
            n
        }),
    };
    do_pamate(pamat, &kluc, n.as_ref());
    n
}

/// Doplní titul názvami z TMDB (TMDB ID, pôvodný a anglický názov, rok premiéry).
pub fn dopln(t: &mut TitulKniznice, n: &NazvyTmdb) {
    t.tmdb = Some(n.id);
    t.povodny = Some(n.povodny.clone());
    t.anglicky.clone_from(&n.anglicky);
    t.rok = n.rok.or(t.rok);
}

/// Skutočný prenos cez sieť aplikácie (jedno spojenie, HTTPS s overením servera).
pub fn prenos_siete(adresa: &str, polia: &[(&str, &str)]) -> Result<String, String> {
    let mut s = crate::siet::SietOrchidea::nova();
    let (stav, telo) = s.ziskaj_text(adresa, polia, NAJVIAC_ODPOVEDE)?;
    match stav {
        200..=299 => Ok(telo),
        // 404 = titul s týmto ID nie je – zapamätá sa ako „nenašlo sa“
        404 => Ok(String::new()),
        s => Err(format!("HTTP {s}")),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn pamat(meno: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h480-tmdb-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn token_a_adresy() {
        assert!(je_token_v4("eyJhbGciOiJIUzI1NiJ9.eyJhdWQiOiJ4In0.podpis"));
        assert!(!je_token_v4("0123456789abcdef0123456789abcdef"));
        let (a, p) =
            ziadost("0123456789abcdef0123456789abcdef", &cesta(false, None, "Lipka & Javor", Some(2020)));
        assert_eq!(
            a,
            "https://api.themoviedb.org/3/search/movie?query=Lipka%20%26%20Javor&include_adult=false&language=cs-CZ\
             &year=2020&api_key=0123456789abcdef0123456789abcdef"
        );
        assert_eq!(p, None);
        let (a, p) = ziadost("eyJa.eyJb.c", &cesta(true, Some(77), "", None));
        assert_eq!(
            (a.as_str(), p.as_deref()),
            ("https://api.themoviedb.org/3/tv/77?language=en-US", Some("Bearer eyJa.eyJb.c"))
        );
    }

    #[test]
    fn hladanie_s_rokom_a_bez_neho() {
        let telo = r#"{"results":[
            {"id":1,"title":"Other Film","original_title":"Other Film","release_date":"2019-05-01"},
            {"id":2,"title":"Invented Film","original_title":"Выдуманный фильм","release_date":"2020-01-02"}]}"#;
        let n = rozober_hladanie(telo, false, "Vymyslený film", Some(2020)).unwrap();
        assert_eq!((n.id, n.anglicky.as_deref(), n.rok), (2, Some("Invented Film"), Some(2020)));
        assert_eq!(rozober_hladanie(telo, false, "Vymyslený film", None), None, "bez roka nejednoznačné");
        assert_eq!(rozober_hladanie(telo, false, "Other Film", None).map(|n| n.id), Some(1));
        // premiéra o rok neskôr ako výroba len pri rovnakom názve
        assert_eq!(rozober_hladanie(telo, false, "Other Film", Some(2018)).map(|n| n.id), Some(1));
        assert_eq!(rozober_hladanie(telo, false, "Vymyslený film", Some(2021)), None);
        // český názov z hľadania a presný rok majú prednosť pred poradím
        let telo = r#"{"results":[
            {"id":3,"title":"Lipka","original_title":"Linden Tree","release_date":"1999-05-01"},
            {"id":4,"title":"Lipka","original_title":"Linden","release_date":"2015-05-01"}]}"#;
        assert_eq!(rozober_hladanie(telo, false, "Lipka", Some(2015)).map(|n| n.id), Some(4));
        // seriál: rok v programe je rok série – titul, ktorý vznikol až po nej, to nie je
        let tv = r#"{"results":[
            {"id":6,"name":"Lipka a Javor","original_name":"Lipka","first_air_date":"2020-01-01"},
            {"id":7,"name":"Lipka a Javor","original_name":"Linden and Maple","first_air_date":"1997-01-01"}]}"#;
        assert_eq!(rozober_hladanie(tv, true, "Lipka a Javor", Some(2004)).map(|n| n.id), Some(7));
        assert!(!cesta(true, None, "Lipka", Some(2004)).contains("2004"));
        let tv = r#"{"id":5,"name":"Linden and Maple","original_name":"Lipka a Javor","first_air_date":"2018-09-09"}"#;
        let n = rozober_detail(tv, true).unwrap();
        assert_eq!((n.povodny.as_str(), n.rok), ("Lipka a Javor", Some(2018)));
    }

    #[test]
    fn jedno_volanie_a_pamat() {
        let d = pamat("volanie");
        let t = TitulKniznice {
            druh: DruhTitulu::Diel { seria: 1, diel: Some(1) },
            nazov: "SK | Lipka a Javor".into(),
            ..TitulKniznice::default()
        };
        let mut volani = 0;
        let mut prenos = |a: &str, _: &[(&str, &str)]| -> Result<String, String> {
            volani += 1;
            assert!(a.contains("/search/tv?query=Lipka%20a%20Javor"), "bez predpony poskytovateľa: {a}");
            Ok(r#"{"results":[{"id":5,"name":"Linden and Maple","original_name":"Lipka a Javor"}]}"#.into())
        };
        let n = zisti(&t, "kluc", &d, &mut prenos).unwrap();
        assert_eq!(n.id, 5);
        assert_eq!(n.anglicky, None, "pôvodný názov je latinkou");
        let n2 = zisti(&t, "kluc", &d, &mut prenos).unwrap();
        assert_eq!(n2, n);
        assert_eq!(volani, 1, "druhý diel z pamäte");
        let pamat_text = std::fs::read_to_string(d.join(SUBOR_PAMATE)).unwrap();
        assert!(!pamat_text.contains("kluc"), "token nie je v pamäti");
        // pôvodný názov mimo latinky: druhé volanie (detail) dá anglický názov
        let film = TitulKniznice {
            druh: DruhTitulu::Film,
            nazov: "Vymyslený film".into(),
            rok: Some(2020),
            ..TitulKniznice::default()
        };
        let mut prenos = |a: &str, _: &[(&str, &str)]| -> Result<String, String> {
            Ok(if a.contains("/movie/2?") {
                r#"{"id":2,"title":"Invented Film","original_title":"Выдуманный фильм","release_date":"2020-01-02"}"#
            } else {
                r#"{"results":[{"id":2,"title":"Vymyšlený film","original_title":"Выдуманный фильм","release_date":"2020-01-02"}]}"#
            }
            .into())
        };
        assert_eq!(zisti(&film, "kluc", &d, &mut prenos).unwrap().anglicky.as_deref(), Some("Invented Film"));
        // bez tokenu a pri relácii sa nevolá
        let mut nikdy = |_: &str, _: &[(&str, &str)]| -> Result<String, String> { panic!("nemá volať") };
        assert_eq!(zisti(&t, "", &d, &mut nikdy), None);
        let r = TitulKniznice { druh: DruhTitulu::Relacia, ..t };
        assert_eq!(zisti(&r, "kluc", &d, &mut nikdy), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
