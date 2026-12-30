//! Tvar údajov LÝRY pre stránku (`Ly…` v `pc/rozhranie/src/program/most.ts`).

use crate::hudba::kniznica::Kniznica;
use crate::hudba::moje::{Moje, Zoznam};
use crate::hudba::rad::Polozka;
use crate::riadenie::most::{obj, volitelny};
use orchidea_media::json::Json;
use std::collections::HashSet;

pub type Polia = Vec<(&'static str, Json)>;

/// Kľúče: písmeno druhu a číslo.
pub fn kluc(druh: char, id: u64) -> String {
    format!("{druh}{id:x}")
}

pub fn citaj_kluc(kluc: &str, druh: char) -> Option<u64> {
    u64::from_str_radix(kluc.strip_prefix(druh)?, 16).ok()
}

pub fn cislo(n: usize) -> Json {
    (n as u64).into()
}

fn nenulove(n: impl Into<u64>) -> Json {
    match n.into() {
        0 => Json::Null,
        n => n.into(),
    }
}

/// Čo treba na výpis: knižnica a čo je v nej obľúbené.
pub struct Vypis<'a> {
    pub k: &'a Kniznica,
    skladby: HashSet<u64>,
    albumy: HashSet<usize>,
}

impl<'a> Vypis<'a> {
    pub fn novy(k: &'a Kniznica, moje: &Moje) -> Vypis<'a> {
        let albumy = moje.oblubene_albumy(k).into_iter().collect();
        Vypis { k, skladby: moje.skladby.iter().copied().collect(), albumy }
    }

    pub fn polia_skladby(&self, i: usize) -> Polia {
        let s = &self.k.skladby[i];
        let (a, u) = (&self.k.albumy[s.album], s.udaje());
        vec![
            ("kluc", kluc('s', s.id()).into()),
            ("nazov", u.nazov.as_str().into()),
            ("interpret", self.k.interpret_textom(s).into()),
            ("interpret_kluc", kluc('i', self.k.interpreti[s.interpret].id).into()),
            ("album", a.nazov.as_str().into()),
            ("album_kluc", kluc('a', a.id).into()),
            ("disk", nenulove(s.disk)),
            ("cislo", nenulove(s.cislo)),
            ("trvanie_s", nenulove(u64::from(u.trvanie_ms).div_ceil(1000))),
            ("kvalita", u.kvalita.as_str().into()),
            ("obal", a.obal.is_some().into()),
            ("oblubena", self.skladby.contains(&s.id()).into()),
        ]
    }

    pub fn skladba(&self, i: usize) -> Json {
        obj(self.polia_skladby(i))
    }

    pub fn polozka_radu(&self, p: Polozka) -> Json {
        let mut v = match self.k.skladba(p.skladba) {
            Some(i) => self.polia_skladby(i),
            // súbor medzitým zmizol; miesto v rade ostáva, aby sedeli poradia
            None => vec![
                ("kluc", kluc('s', p.skladba).into()),
                ("nazov", "Skladba už v knižnici nie je".into()),
                ("interpret", "".into()),
                ("interpret_kluc", "".into()),
                ("album", "".into()),
                ("album_kluc", "".into()),
                ("disk", Json::Null),
                ("cislo", Json::Null),
                ("trvanie_s", Json::Null),
                ("kvalita", "".into()),
                ("obal", false.into()),
                ("oblubena", false.into()),
            ],
        };
        let chyba = p.chyba || self.k.skladba(p.skladba).is_none();
        v.extend([("k", Json::from(p.k)), ("chyba", chyba.into())]);
        obj(v)
    }

    pub fn polia_albumu(&self, i: usize) -> Polia {
        let a = &self.k.albumy[i];
        let interpret = a.interpret.map(|i| kluc('i', self.k.interpreti[i].id));
        let zaner = a.zanre.first().map(|z| self.k.zanre[*z].0.as_str());
        vec![
            ("kluc", kluc('a', a.id).into()),
            ("nazov", a.nazov.as_str().into()),
            ("interpret", self.k.meno_interpreta(a).into()),
            ("interpret_kluc", volitelny(interpret.as_deref())),
            ("rok", nenulove(a.rok)),
            ("zaner", volitelny(zaner)),
            ("kvalita", a.kvalita.as_str().into()),
            ("skladieb", cislo(a.skladby.len())),
            ("trvanie_s", a.trvanie_s.into()),
            ("obal", a.obal.is_some().into()),
            ("oblubeny", self.albumy.contains(&i).into()),
        ]
    }

    pub fn album(&self, i: usize) -> Json {
        obj(self.polia_albumu(i))
    }

    pub fn polia_interpreta(&self, i: usize) -> Polia {
        let x = &self.k.interpreti[i];
        let obaly = x.albumy.iter().map(|a| &self.k.albumy[*a]).filter(|a| a.obal.is_some()).take(2);
        vec![
            ("kluc", kluc('i', x.id).into()),
            ("nazov", x.nazov.as_str().into()),
            ("albumov", cislo(x.albumy.len())),
            ("skladieb", cislo(x.skladby.len())),
            ("trvanie_s", x.trvanie_s.into()),
            ("obaly", Json::Pole(obaly.map(|a| kluc('a', a.id).into()).collect())),
        ]
    }

    pub fn interpret(&self, i: usize) -> Json {
        obj(self.polia_interpreta(i))
    }

    /// Zoznam skladieb; počíta sa len to, čo v knižnici práve je.
    pub fn zoznam(&self, z: &Zoznam) -> Json {
        let skladby: Vec<usize> = z.skladby.iter().filter_map(|s| self.k.skladba(*s)).collect();
        let mut obaly: Vec<usize> = Vec::new();
        for i in &skladby {
            let a = self.k.skladby[*i].album;
            if self.k.albumy[a].obal.is_some() && !obaly.contains(&a) {
                obaly.push(a);
            }
            if obaly.len() == 4 {
                break;
            }
        }
        obj(vec![
            ("kluc", kluc('z', z.id).into()),
            ("nazov", z.nazov.as_str().into()),
            ("skladieb", cislo(skladby.len())),
            ("trvanie_s", self.k.trvanie(skladby).into()),
            ("obaly", Json::Pole(obaly.into_iter().map(|a| kluc('a', self.k.albumy[a].id).into()).collect())),
        ])
    }
}

/// Jedna strana zoznamu; písmená len s prvou.
pub fn strana(
    nacitava: bool,
    v: &[usize],
    (od, pocet): (usize, usize),
    pismena: Option<Vec<(&'static str, usize)>>,
    tvar: impl Fn(usize) -> Json,
) -> Polia {
    let mut o = vec![
        ("nacitava", nacitava.into()),
        ("celkom", cislo(v.len())),
        ("polozky", Json::Pole(v.iter().skip(od).take(pocet).map(|i| tvar(*i)).collect())),
    ];
    if let Some(p) = pismena.filter(|_| od == 0) {
        let p = p.into_iter().map(|(p, i)| Json::Pole(vec![p.into(), cislo(i)]));
        o.push(("pismena", Json::Pole(p.collect())));
    }
    o
}
