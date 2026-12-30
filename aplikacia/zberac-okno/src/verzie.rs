//! Verzia sa volá podľa dňa a času, kedy vznikla (`_verzie.txt`); odtlačok vidí len vývoj.

use crate::slova::{datum, hodiny, z_casu};
use sklenik_merania::prehlad::{miestny, riadok_verzie};

#[derive(Debug, Clone, Default)]
pub struct Verzie {
    /// (odtlačok, čas zostavenia, druh balíka)
    v: Vec<(String, u64, String)>,
}

fn rovnaka(a: &str, b: &str) -> bool {
    a.len() >= 7 && b.len() >= 7 && (a.starts_with(b) || b.starts_with(a))
}

impl Verzie {
    pub fn z_textu(t: &str) -> Verzie {
        let v = t.lines().filter_map(riadok_verzie).map(|(o, c, d)| (o, c, d.to_string())).collect();
        Verzie { v }
    }

    pub fn pridaj(&mut self, odtlacok: &str, cas: u64, druh: &str) {
        if cas > 0 && self.cas(odtlacok).is_none() {
            self.v.push((odtlacok.to_ascii_lowercase(), cas, druh.into()));
        }
    }

    pub fn cas(&self, odtlacok: &str) -> Option<u64> {
        let o = odtlacok.trim().to_ascii_lowercase();
        self.v.iter().find(|x| rovnaka(&x.0, &o)).map(|x| x.1)
    }

    /// Najnovší balík krabičiek.
    pub fn najnovsia(&self) -> Option<&str> {
        self.v.iter().filter(|x| x.2 == "klic").max_by_key(|x| x.1).map(|x| x.0.as_str())
    }

    /// „30. 12. 14:20“; neznámy odtlačok ostane odtlačkom.
    pub fn text(&self, odtlacok: &str) -> String {
        self.cas(odtlacok).map_or_else(
            || odtlacok.trim().to_string(),
            |c| {
                let m = z_casu(miestny(c));
                format!("{} {}", datum(m), hodiny(m))
            },
        )
    }

    /// „30. 12.“ na os grafu.
    pub fn kratko(&self, odtlacok: &str) -> String {
        self.cas(odtlacok).map_or_else(|| odtlacok.trim().to_string(), |c| datum(z_casu(miestny(c))))
    }

    /// Dosadí dátumy za odtlačky v zátvorkách `{…}`.
    pub fn dosad(&self, t: &str) -> String {
        let mut v = String::with_capacity(t.len());
        let mut zvysok = t;
        while let Some((pred, za)) = zvysok.split_once('{') {
            v += pred;
            let Some((o, dalej)) = za.split_once('}') else {
                return v + "{" + za;
            };
            v += &self.text(o);
            zvysok = dalej;
        }
        v + zvysok
    }

    /// Má `a` aspoň taký nový čas ako `b`, alebo je to tá istá verzia?
    pub fn aspon(&self, a: &str, b: &str) -> bool {
        rovnaka(a, b) || self.cas(a).zip(self.cas(b)).is_some_and(|(a, b)| a >= b)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::slova::na_cas;

    #[test]
    fn datum_verzie_a_dosadenie() {
        // 30. 12. 2026 13:20 UTC = 14:20
        let c = 1_798_636_800;
        let v = Verzie::z_textu(&format!(
            "# hlavička\nabc1234 | {c} | klic\nbbb2222 | {} | klic\nccc3333 | {} | zberac\n",
            c - 60_000,
            c + 9000
        ));
        assert_eq!(na_cas(z_casu(miestny(c))), (2026, 12, 30, 14, 20, 0));
        assert_eq!(v.text("abc1234f"), "30. 12. 14:20");
        assert_eq!(v.kratko("abc1234"), "30. 12.");
        assert_eq!(v.text("fff0000"), "fff0000");
        assert_eq!(v.najnovsia(), Some("abc1234"));
        assert_eq!(v.dosad("Na {abc1234} a {fff0000}."), "Na 30. 12. 14:20 a fff0000.");
        assert_eq!(v.dosad("bez {konca"), "bez {konca");
        assert!(
            v.aspon("abc1234", "bbb2222") && !v.aspon("bbb2222", "abc1234") && v.aspon("fff0000", "fff0000")
        );
    }
}
