//! Kľúč titulu pre stránku; tvar je ako pri IPTV, aby z kľúča dielu vedela zistiť seriál: `f<id>` film, `s<id>` seriál,
//! `r<seriál>.<id>` séria, `d<seriál>.<id>` diel.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kluc {
    Film(String),
    Serial(String),
    /// seriál, séria
    Seria(String, String),
    /// seriál (prázdny, keď ho server neuviedol), diel
    Diel(String, String),
}

impl Kluc {
    pub fn citaj(t: &str) -> Option<Kluc> {
        let (druh, zvysok) = t.split_at_checked(1)?;
        let dvojica = || zvysok.split_once('.').map(|(s, id)| (cisty(s), cisty(id)));
        let k = match druh {
            "f" => Kluc::Film(cisty(zvysok)),
            "s" => Kluc::Serial(cisty(zvysok)),
            "r" => dvojica().map(|(s, id)| Kluc::Seria(s, id))?,
            "d" => dvojica().map(|(s, id)| Kluc::Diel(s, id))?,
            _ => return None,
        };
        (!k.id().is_empty()).then_some(k)
    }

    pub fn zapis(&self) -> String {
        // bodka v čísle servera by kľúč rozdelila inde
        let t = |id: &str| id.replace('%', "%25").replace('.', "%2E");
        match self {
            Kluc::Film(id) => format!("f{}", t(id)),
            Kluc::Serial(id) => format!("s{}", t(id)),
            Kluc::Seria(s, id) => format!("r{}.{}", t(s), t(id)),
            Kluc::Diel(s, id) => format!("d{}.{}", t(s), t(id)),
        }
    }

    /// Číslo titulu, série alebo dielu na serveri.
    pub fn id(&self) -> &str {
        match self {
            Kluc::Film(id) | Kluc::Serial(id) | Kluc::Seria(_, id) | Kluc::Diel(_, id) => id,
        }
    }
}

fn cisty(t: &str) -> String {
    t.replace("%2E", ".").replace("%25", "%")
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn tam_a_spat() {
        let v = [
            Kluc::Film("a1".into()),
            Kluc::Serial("s.1%2E".into()),
            Kluc::Seria("s1".into(), "r1".into()),
            Kluc::Diel("s.1".into(), "e%1".into()),
            Kluc::Diel(String::new(), "e1".into()),
        ];
        for k in v {
            assert_eq!(Kluc::citaj(&k.zapis()), Some(k));
        }
        assert_eq!(Kluc::Diel("s1".into(), "e1".into()).zapis(), "ds1.e1");
        for t in ["", "f", "x1", "ds1", "rs1."] {
            assert_eq!(Kluc::citaj(t), None, "{t}");
        }
    }
}
