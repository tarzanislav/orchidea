//! **Odporúčania** – čo iný program odporúča pozerať (formát `odporucania`, verzia 1; navrhla Večernica, vlastník
//! schválil 28. 12. 2026). V spoločnom priečinku má každá zostava jeden súbor
//! `odporucania-<zostava>-<program>.json`; prepisuje ho iba ten, kto ho píše.
//!
//! - relácia má všetko ako vo výbere relácií ([`crate::oznacene`]) a navyše `poradie`, `preco` a `chod`,
//! - najprv idú relácie s poradím, za nimi ostatné tak, ako sú v súbore,
//! - prázdne `relacie` zrušia doterajšie odporúčania; bez `platiDo` platia do konca poslednej prečítanej relácie,
//! - neznámy dôvod alebo pole sa preskočí a relácia ostane; záznam bez povinného poľa sa vynechá,
//! - `vytvorene` viac ako deň v budúcnosti je chyba (počítač so zlými hodinami by prebil všetky ostatné).
//!
//! Odporúčanie **nikdy nespustí sťahovanie**: pole `relacie` je rovnaké ako vo výbere, preto sa vždy overí `format`.

use orchidea_media::json::Json;

use crate::json::{ChybaSuboru, cislo, otvor, text};
use crate::oznacene::OznacenaRelacia;

pub const FORMAT: &str = "odporucania";
pub const VERZIA: u64 = 1;
/// Najviac relácií v súbore.
pub const NAJVIAC_RELACII: usize = 200;
const DEN: i64 = 86_400;

/// Druh odporúčaní.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Zostava {
    /// večerné plagáty
    Plagaty,
    Jedalnicek,
    Tyzden,
}

impl Zostava {
    pub fn id(self) -> &'static str {
        match self {
            Zostava::Plagaty => "plagaty",
            Zostava::Jedalnicek => "jedalnicek",
            Zostava::Tyzden => "tyzden",
        }
    }

    pub fn z_id(t: &str) -> Option<Zostava> {
        [Zostava::Plagaty, Zostava::Jedalnicek, Zostava::Tyzden].into_iter().find(|z| z.id() == t)
    }
}

/// Dôvody, ktoré poznáme (vetu si každý program napíše sám).
pub const DOVODY: [&str; 7] = ["chcem", "pripnute", "hodnotenie", "premiera", "nazivo", "prehlad", "cas"];

/// Jedna odporúčaná relácia.
#[derive(Debug, Clone, PartialEq)]
pub struct Odporucana {
    pub relacia: OznacenaRelacia,
    pub preco: Option<&'static str>,
    /// chod jedálnička ([`crate::jedalnicek::CHODY`])
    pub chod: Option<&'static str>,
}

/// Prečítaný súbor.
#[derive(Debug, Clone, PartialEq)]
pub struct Odporucania {
    /// `None` = zostava, ktorú nepoznáme – neukazuje sa
    pub zostava: Option<Zostava>,
    pub vytvorene: i64,
    /// prázdne odporúčania koniec nemajú
    pub plati_do: Option<i64>,
    pub relacie: Vec<Odporucana>,
    /// záznamy bez povinného poľa
    pub vynechanych: usize,
}

impl Odporucania {
    pub fn citaj(t: &str, teraz: i64) -> Result<Odporucania, ChybaSuboru> {
        let j = otvor(t, FORMAT, VERZIA)?;
        let zle = |t: &str| ChybaSuboru::Json(t.into());
        let vytvorene = cislo(&j, "vytvorene").ok_or_else(|| zle("chýba čas vytvorenia"))? as i64;
        if vytvorene > teraz + DEN {
            return Err(zle("čas vytvorenia je v budúcnosti"));
        }
        let Some(Json::Pole(p)) = j.kluc("relacie") else { return Err(zle("chýbajú relácie")) };
        let mut v: Vec<(Option<i64>, Odporucana)> = Vec::new();
        let mut vynechanych = 0;
        for x in p.iter().take(NAJVIAC_RELACII) {
            let Some(relacia) = OznacenaRelacia::z_json(x) else {
                vynechanych += 1;
                continue;
            };
            let znamy =
                |k: &str, v: &[&'static str]| text(x, k).and_then(|t| v.iter().copied().find(|d| *d == t));
            v.push((
                x.kluc("poradie").and_then(Json::cele_so_znamienkom),
                Odporucana {
                    relacia,
                    preco: znamy("preco", &DOVODY),
                    chod: znamy("chod", &crate::jedalnicek::CHODY.map(|c| c.id)),
                },
            ));
        }
        // triedenie je stabilné: rovnaké poradie a relácie bez poradia ostanú tak, ako idú v súbore
        v.sort_by_key(|(p, _)| p.map_or((1, 0), |p| (0, p)));
        let relacie: Vec<Odporucana> = v.into_iter().map(|x| x.1).collect();
        let koniec = relacie.iter().map(|r| r.relacia.do_).max();
        Ok(Odporucania {
            zostava: text(&j, "zostava").and_then(|z| Zostava::z_id(&z)),
            vytvorene,
            plati_do: koniec.map(|k| cislo(&j, "platiDo").map_or(k, |d| d as i64)),
            relacie,
            vynechanych,
        })
    }

    /// Majú sa ešte ukazovať?
    pub fn platia(&self, teraz: i64) -> bool {
        self.zostava.is_some() && self.plati_do.is_some_and(|d| teraz < d)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const TERAZ: i64 = 1_798_480_800;

    fn mena(o: &Odporucania) -> Vec<(&str, Option<&str>)> {
        o.relacie.iter().map(|r| (r.relacia.nazov.as_str(), r.preco)).collect()
    }

    #[test]
    fn spolocne_vzory() {
        let o = Odporucania::citaj(include_str!("../tests/vymena/odporucania-uplny.json"), TERAZ).unwrap();
        assert_eq!((o.zostava, o.vynechanych, o.plati_do), (Some(Zostava::Plagaty), 0, Some(1_798_496_100)));
        assert_eq!(
            mena(&o),
            [
                ("Smiech do tmy", Some("chcem")),
                ("Doktor Hrach", Some("hodnotenie")),
                ("Hokej: Horná Lúka – Dolná Lúka", Some("nazivo")),
                ("Tajomstvo starej veže", Some("premiera")),
            ]
        );
        assert!(o.platia(TERAZ) && !o.platia(1_798_496_100));

        let t = include_str!("../tests/vymena/odporucania-chybajuce-polia.json");
        let o = Odporucania::citaj(t, TERAZ).unwrap();
        assert_eq!((o.vynechanych, o.plati_do), (2, Some(1_798_494_600)));
        assert_eq!(
            mena(&o),
            [("Iba povinné polia", None), ("Neznámy kód dôvodu", None), ("Bez poradia", Some("hodnotenie"))]
        );
        assert_eq!(o.relacie[0].chod, Some("hlavny"));

        let t = include_str!("../tests/vymena/odporucania-vyssia-verzia.json");
        assert!(matches!(
            Odporucania::citaj(t, TERAZ),
            Err(ChybaSuboru::NovsiaVerzia { verzia: 2, poznane: 1 })
        ));
    }

    #[test]
    fn okrajove_pripady() {
        let s = |telo: &str| {
            Odporucania::citaj(&format!(r#"{{"format":"odporucania","verzia":1,{telo}}}"#), TERAZ)
        };
        let r = |n: &str, p: &str| format!(r#"{{"stanica":"a","od":10,"do":20,"nazov":"{n}"{p}}}"#);
        // poradie: 2, 5, potom bez poradia v poradí súboru
        let v = [r("a", ""), r("b", r#","poradie":5"#), r("c", ""), r("d", r#","poradie":2"#)].join(",");
        let o = s(&format!(r#""vytvorene":1,"zostava":"tyzden","relacie":[{v}]"#)).unwrap();
        assert_eq!(o.relacie.iter().map(|r| r.relacia.nazov.as_str()).collect::<String>(), "dbac");
        // prázdne odporúčania sa prečítajú, ale nič neukážu
        let o = s(r#""vytvorene":1,"zostava":"plagaty","relacie":[]"#).unwrap();
        assert!(o.relacie.is_empty() && !o.platia(0));
        // neznáma zostava sa neukáže, zlé hodiny a chýbajúce pole sú chyba
        assert!(
            !s(&format!(r#""vytvorene":1,"zostava":"ine","relacie":[{}]"#, r("a", ""))).unwrap().platia(0)
        );
        assert!(s(&format!(r#""vytvorene":{},"zostava":"plagaty","relacie":[]"#, TERAZ + 2 * DEN)).is_err());
        assert!(s(r#""vytvorene":1,"zostava":"plagaty""#).is_err());
        assert!(s(r#""zostava":"plagaty","relacie":[]"#).is_err());
        // výber relácií nie je odporúčanie a naopak
        let vyber = r#"{"format":"vyber-relacii","verzia":1,"vytvorene":1,"relacie":[]}"#;
        assert_eq!(Odporucania::citaj(vyber, 0), Err(ChybaSuboru::InyFormat));
        let odporucania = include_str!("../tests/vymena/odporucania-uplny.json");
        assert!(crate::Oznacene::citaj(odporucania).is_err(), "odporúčanie sa nikdy nesťahuje");
    }
}
