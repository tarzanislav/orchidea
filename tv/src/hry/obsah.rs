//! **Sady otázok** (H436, kap. 3.2) – textový súbor UTF-8, ktorý učiteľ napíše v Poznámkovom bloku na hocijakom
//! PC (na karte `ORCHIDEA/HRY/KVIZY/*.txt`; súbor číta hostiteľ) alebo vstavaná sada hry. Formát:
//!
//! ```text
//! # Kyberbezpečnosť – heslá
//! ? Ktoré heslo je najbezpečnejšie?
//! - 12345678
//! + Tri-slony-pijú-čaj-pri-mori
//! - Heslo2026
//! ! Dlhá veta z náhodných slov sa ťažko uhádne a ľahko zapamätá.
//! * cas 30
//!
//! ? Banka vás e-mailom žiada o heslo. Je to v poriadku?
//! = nepravda
//! ! Banka nikdy nežiada heslo e-mailom ani telefonicky.
//! ```
//!
//! `#` názov sady (prvý) alebo komentár, `?` otázka, `+` správna a `-` nesprávna možnosť (spolu 2 až 4),
//! `=` pravda / nepravda, `!` vysvetlenie, `*` voľby (`cas` v sekundách, `body`). **Chyba v súbore** → číslo riadka
//! a čo je zle; ostatné otázky fungujú. Číselná odpoveď (odhad) príde s hrou Odhadni!.

use super::kviz::Uloha;
use crate::texty::{self, Jazyk};

/// Najviac možností (A–D).
pub const NAJVIAC_MOZNOSTI: usize = 4;

/// Správna odpoveď otázky.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Odpoved {
    /// výber z možností: (text, správna)
    Vyber(Vec<(String, bool)>),
    /// pravda alebo nepravda
    PravdaNepravda(bool),
}

/// Otázka zo sady.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Otazka {
    pub riadok: usize,
    pub text: String,
    pub odpoved: Odpoved,
    pub preco: String,
    /// čas na otázku v ms (`None` = podľa hry)
    pub cas_ms: Option<u32>,
    pub body: Option<u64>,
}

/// Chyba v súbore (riadok od 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChybaSady {
    pub riadok: usize,
    pub dovod: &'static str,
}

/// Sada otázok.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sada {
    pub nazov: String,
    pub otazky: Vec<Otazka>,
    pub chyby: Vec<ChybaSady>,
}

/// Rozpracovaná otázka počas čítania.
#[derive(Default)]
struct Rozpracovana {
    riadok: usize,
    text: String,
    moznosti: Vec<(String, bool)>,
    pravda: Option<bool>,
    preco: String,
    cas_ms: Option<u32>,
    body: Option<u64>,
}

fn pravda(t: &str) -> Option<bool> {
    match t.trim().to_lowercase().as_str() {
        "pravda" | "áno" | "ano" | "true" | "yes" | "správne" | "spravne" | "správně" => Some(true),
        "nepravda" | "nie" | "ne" | "false" | "no" | "nesprávne" | "nespravne" | "špatně" => Some(false),
        _ => None,
    }
}

impl Sada {
    /// Prečíta sadu; chybné otázky vynechá a zapíše do [`Sada::chyby`].
    pub fn citaj(text: &str) -> Sada {
        let mut s = Sada::default();
        let mut r: Option<Rozpracovana> = None;
        let uzavri = |r: &mut Option<Rozpracovana>, s: &mut Sada| {
            let Some(o) = r.take() else { return };
            let chyba = |dovod| ChybaSady { riadok: o.riadok, dovod };
            let odpoved = match (o.pravda, o.moznosti.len()) {
                (Some(_), n) if n > 0 => return s.chyby.push(chyba("pravda/nepravda aj možnosti naraz")),
                (Some(p), _) => Odpoved::PravdaNepravda(p),
                (None, n) if n < 2 => {
                    return s.chyby.push(chyba("otázka potrebuje aspoň 2 možnosti alebo ="));
                }
                (None, n) if n > NAJVIAC_MOZNOSTI => return s.chyby.push(chyba("najviac 4 možnosti (A–D)")),
                (None, _) => {
                    let spravnych = o.moznosti.iter().filter(|(_, sp)| *sp).count();
                    if spravnych != 1 {
                        return s.chyby.push(chyba("práve jedna možnosť musí byť správna (+)"));
                    }
                    Odpoved::Vyber(o.moznosti)
                }
            };
            if o.text.is_empty() {
                return s.chyby.push(chyba("prázdna otázka"));
            }
            s.otazky.push(Otazka {
                riadok: o.riadok,
                text: o.text,
                odpoved,
                preco: o.preco,
                cas_ms: o.cas_ms,
                body: o.body,
            });
        };
        for (i, riadok) in text.lines().enumerate() {
            let n = i + 1;
            let riadok = riadok.trim_end_matches('\r').trim();
            let riadok = riadok.strip_prefix('\u{feff}').unwrap_or(riadok);
            if riadok.is_empty() {
                continue;
            }
            let (znak, zvysok) = riadok.split_at(riadok.chars().next().map_or(0, char::len_utf8));
            let zvysok = zvysok.trim();
            match znak {
                "#" => {
                    if s.nazov.is_empty() && s.otazky.is_empty() && r.is_none() {
                        s.nazov = zvysok.to_string();
                    }
                }
                "?" => {
                    uzavri(&mut r, &mut s);
                    r = Some(Rozpracovana { riadok: n, text: zvysok.to_string(), ..Default::default() });
                }
                "+" | "-" | "=" | "!" | "*" => {
                    let Some(o) = r.as_mut() else {
                        s.chyby.push(ChybaSady { riadok: n, dovod: "riadok pred prvou otázkou (?)" });
                        continue;
                    };
                    match znak {
                        "+" | "-" if zvysok.is_empty() => {
                            s.chyby.push(ChybaSady { riadok: n, dovod: "prázdna možnosť" })
                        }
                        "+" | "-" => o.moznosti.push((zvysok.to_string(), znak == "+")),
                        "=" => match pravda(zvysok) {
                            Some(p) => o.pravda = Some(p),
                            None => s
                                .chyby
                                .push(ChybaSady { riadok: n, dovod: "za = patrí pravda alebo nepravda" }),
                        },
                        "!" => {
                            if !o.preco.is_empty() {
                                o.preco.push(' ');
                            }
                            o.preco.push_str(zvysok);
                        }
                        _ => {
                            let mut c = zvysok.split_whitespace();
                            match (c.next(), c.next().and_then(|h| h.parse::<u64>().ok())) {
                                (Some("cas"), Some(sek)) if (5..=600).contains(&sek) => {
                                    o.cas_ms = Some(sek as u32 * 1000)
                                }
                                (Some("body"), Some(b)) if (1..=10_000).contains(&b) => o.body = Some(b),
                                _ => s.chyby.push(ChybaSady {
                                    riadok: n,
                                    dovod: "neznáma voľba (cas 5–600, body 1–10000)",
                                }),
                            }
                        }
                    }
                }
                _ => s
                    .chyby
                    .push(ChybaSady { riadok: n, dovod: "riadok musí začínať znakom # ? + - = ! *" }),
            }
        }
        uzavri(&mut r, &mut s);
        s
    }

    /// Úlohy kvízu v jazyku `j`: poradie otázok aj možností zamiešané podľa `semienka` (správna nie je stále prvá),
    /// najviac `pocet` otázok; pri `najviac_moznosti` (Pokojné tempo 3) sa vynechajú nadbytočné zlé možnosti.
    pub fn ulohy(&self, semienko: u64, pocet: usize, najviac_moznosti: usize, j: Jazyk) -> Vec<Uloha> {
        let mut x = semienko.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut dalsie = move || {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        // Fisher–Yates
        let mut poradie: Vec<usize> = (0..self.otazky.len()).collect();
        for i in (1..poradie.len()).rev() {
            poradie.swap(i, (dalsie() % (i as u64 + 1)) as usize);
        }
        poradie
            .into_iter()
            .take(pocet)
            .map(|i| {
                let o = &self.otazky[i];
                let (moznosti, spravna) = match &o.odpoved {
                    Odpoved::PravdaNepravda(p) => (
                        vec![
                            texty::text(j, "hry.kviz.pravda").to_string(),
                            texty::text(j, "hry.kviz.nepravda").to_string(),
                        ],
                        usize::from(!*p),
                    ),
                    Odpoved::Vyber(m) => {
                        let mut m: Vec<(String, bool)> = m.clone();
                        // nadbytočné zlé možnosti preč (od konca), správna ostane
                        while m.len() > najviac_moznosti.max(2) {
                            if let Some(z) = m.iter().rposition(|(_, sp)| !sp) {
                                m.remove(z);
                            }
                        }
                        for i in (1..m.len()).rev() {
                            m.swap(i, (dalsie() % (i as u64 + 1)) as usize);
                        }
                        let spravna = m.iter().position(|(_, sp)| *sp).unwrap_or(0);
                        (m.into_iter().map(|(t, _)| t).collect(), spravna)
                    }
                };
                Uloha { zadanie: o.text.clone(), moznosti, spravna, preco: o.preco.clone() }
            })
            .collect()
    }
}

/// Vstavaná sada Kyberbezpečnosť v jazyku `j` (vlastný text; firmy a mená vymyslené).
pub fn kyberbezpecnost(j: Jazyk) -> Sada {
    Sada::citaj(match j {
        Jazyk::Sk => include_str!("sady/kyberbezpecnost-sk.txt"),
        Jazyk::Cs => include_str!("sady/kyberbezpecnost-cs.txt"),
        Jazyk::En => include_str!("sady/kyberbezpecnost-en.txt"),
    })
}

#[cfg(test)]
mod skusky {
    use super::*;

    const PRIKLAD: &str = "\u{feff}# Kyberbezpečnosť – heslá\r\n? Ktoré heslo je najbezpečnejšie?\n- 12345678\n+ Tri-slony-pijú-čaj\n- Heslo2026\n- meno a dátum narodenia\n! Dlhá veta sa ťažko uhádne.\n! A ľahko zapamätá.\n* cas 30\n\n? Banka žiada heslo e-mailom. Je to v poriadku?\n= nepravda\n! Banka nikdy nežiada heslo.\n";

    #[test]
    fn vstavane_sady_bez_chyb_a_v_pisme() {
        let pismo = orchidea_pismo::Pismo::stonka();
        let mut pocty = Vec::new();
        for j in Jazyk::VSETKY {
            let s = kyberbezpecnost(j);
            assert!(s.chyby.is_empty(), "{j:?}: {:?}", s.chyby);
            assert!(s.otazky.len() >= 12, "{j:?}");
            assert!(s.otazky.iter().all(|o| !o.preco.is_empty()), "{j:?}: každá otázka má vysvetlenie");
            for u in s.ulohy(0, 100, 4, j) {
                for t in std::iter::once(&u.zadanie).chain(&u.moznosti).chain(std::iter::once(&u.preco)) {
                    assert!(
                        t.chars().all(|c| c.is_whitespace() || pismo.ma(c)),
                        "{j:?}: znak mimo písma v „{t}“"
                    );
                }
            }
            pocty.push(s.otazky.len());
        }
        assert!(
            pocty.windows(2).all(|w| w[0] == w[1]),
            "rovnaký počet otázok vo všetkých jazykoch: {pocty:?}"
        );
    }

    #[test]
    fn citanie_sady() {
        let s = Sada::citaj(PRIKLAD);
        assert_eq!(s.nazov, "Kyberbezpečnosť – heslá");
        assert!(s.chyby.is_empty(), "{:?}", s.chyby);
        assert_eq!(s.otazky.len(), 2);
        let o = &s.otazky[0];
        assert_eq!(
            (o.riadok, o.cas_ms, o.preco.as_str()),
            (2, Some(30_000), "Dlhá veta sa ťažko uhádne. A ľahko zapamätá.")
        );
        assert_eq!(s.otazky[1].odpoved, Odpoved::PravdaNepravda(false));
    }

    #[test]
    fn chyby_s_cislom_riadka_a_ostatne_funguju() {
        let t = "- pred otázkou\n? bez správnej\n- a\n- b\n? dobrá\n+ áno\n- nie\n? jedna\n+ x\n? veľa\n+ 1\n- 2\n- 3\n- 4\n- 5\n? zlé =\n= možno\n* rychlost 3\nbez znaku\n";
        let s = Sada::citaj(t);
        assert_eq!(s.otazky.len(), 1, "{:?}", s.otazky);
        assert_eq!(s.otazky[0].text, "dobrá");
        let chyby: Vec<(usize, &str)> = s.chyby.iter().map(|c| (c.riadok, c.dovod)).collect();
        assert_eq!(
            chyby,
            [
                (1, "riadok pred prvou otázkou (?)"),
                (2, "práve jedna možnosť musí byť správna (+)"),
                (8, "otázka potrebuje aspoň 2 možnosti alebo ="),
                (10, "najviac 4 možnosti (A–D)"),
                (17, "za = patrí pravda alebo nepravda"),
                (18, "neznáma voľba (cas 5–600, body 1–10000)"),
                (19, "riadok musí začínať znakom # ? + - = ! *"),
                (16, "otázka potrebuje aspoň 2 možnosti alebo ="),
            ]
        );
    }

    #[test]
    fn ulohy_zamiesane_a_pravda_nepravda() {
        let s = Sada::citaj(PRIKLAD);
        let u = s.ulohy(1, 10, 4, Jazyk::Sk);
        assert_eq!(u.len(), 2);
        for x in &u {
            match x.moznosti.len() {
                2 => assert_eq!(
                    (x.moznosti.as_slice(), x.spravna),
                    (["Pravda".to_string(), "Nepravda".to_string()].as_slice(), 1)
                ),
                4 => assert_eq!(x.moznosti[x.spravna], "Tri-slony-pijú-čaj"),
                n => panic!("{n}"),
            }
        }
        // rôzne semienka – správna na rôznych miestach
        let miesta: std::collections::BTreeSet<usize> = (0..30)
            .flat_map(|sem| s.ulohy(sem, 10, 4, Jazyk::Sk))
            .filter(|x| x.moznosti.len() == 4)
            .map(|x| x.spravna)
            .collect();
        assert!(miesta.len() >= 3, "{miesta:?}");
        // Pokojné tempo: 3 možnosti, správna ostane
        for sem in 0..20 {
            for x in s.ulohy(sem, 10, 3, Jazyk::Cs) {
                assert!(x.moznosti.len() <= 3);
                if x.moznosti.len() == 3 {
                    assert_eq!(x.moznosti[x.spravna], "Tri-slony-pijú-čaj");
                }
            }
        }
    }
}
