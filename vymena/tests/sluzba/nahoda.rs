//! Náhodná skúška troch programov s jednou domácnosťou; beží proti skúšobnej službe v pamäti aj proti skutočnej.

use std::collections::BTreeMap;

use orchidea_media::json::{self, Json};
use orchidea_vymena::{Klient, Kluce, Odpoved, Okolie, Sluzba, Stav};

use super::odpoved;

/// Služba, ktorej sa dajú nastaviť poruchy.
pub trait Skuska: Sluzba {
    /// Najbližšia odpoveď sa stratí, nie je spojenie, alebo namiesto služby odpovie `dalej`.
    fn poruchy(&mut self, strat_odpoved: bool, bez_siete: bool, dalej: Option<Odpoved>);
    fn zalohuj(&mut self);
    /// Databáza sa vráti k poslednej zálohe.
    fn obnov(&mut self);
    /// Upratovanie po 90 dňoch: server zabudne zmazané mená.
    fn zabudni(&mut self);
    /// Koľko záznamov je na serveri.
    fn zaznamov(&mut self) -> usize;
}

#[derive(Debug)]
pub struct Pocitac {
    pub teraz: i64,
    pub nahoda: u64,
    pub ulozeny: String,
}

/// Jednoduchá postupnosť na skúšky (xorshift), nikdy nie na skutočné kľúče.
fn dalsie(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}

impl Okolie for Pocitac {
    fn teraz(&self) -> i64 {
        self.teraz
    }
    fn nahoda(&mut self, b: &mut [u8]) -> bool {
        b.iter_mut().for_each(|b| *b = (dalsie(&mut self.nahoda) >> 24) as u8);
        true
    }
    fn uloz(&mut self, s: &Stav) {
        self.ulozeny = s.zapis();
        let spat = Stav::citaj(&self.ulozeny).unwrap();
        // prerušené čítanie všetkého sa po novom spustení začne odznova
        assert!(self.ulozeny.contains(r#""cele":true"#) || spat == *s, "stav sa prečíta presne taký");
    }
}

fn nazov_z(t: &str) -> String {
    json::rozober(t.as_bytes()).unwrap().kluc("z").and_then(Json::text).unwrap()
}
fn obsah_z(kto: usize, nazov: &str, n: u64) -> String {
    format!(r#"{{"format":"skuska","verzia":1,"zariadenie":"p{kto}","z":"{nazov}","n":{n}}}"#)
}
pub fn cislo(t: &str) -> u64 {
    json::rozober(t.as_bytes()).unwrap().kluc("n").and_then(Json::cele).unwrap()
}
pub fn cudzie(k: &Klient) -> Vec<String> {
    let mut v: Vec<String> = k.cudzie().map(String::from).collect();
    v.sort();
    v
}

/// Program po každom kole: prevezme svoje osirelé záznamy, spojí novšie a povie, čo v záznamoch má byť.
fn dorovnaj(i: usize, k: &mut Klient, o: &mut Pocitac, ma: &mut BTreeMap<String, u64>) {
    let mut nove: Vec<String> = std::iter::from_fn(|| k.zober_novsi()).map(|x| x.1).collect();
    for (m, t) in k.zmiznute().map(|z| (z.0.to_string(), z.1.to_string())).collect::<Vec<_>>() {
        k.prevzate(&m);
        if t.contains(&format!("\"p{i}\"")) {
            nove.push(t);
        }
    }
    for t in nove {
        let m = ma.entry(nazov_z(&t)).or_default();
        *m = cislo(&t).max(*m);
    }
    for nazov in k.nase().filter(|n| !ma.contains_key(*n)).map(String::from).collect::<Vec<_>>() {
        k.zmaz(&nazov);
    }
    for (nazov, c) in ma {
        k.nastav(nazov, &obsah_z(i, nazov, *c), 60, o).unwrap();
    }
}

/// Jeden priebeh: `krokov` náhodných udalostí, potom tri dni pokoja a kontrola, že každý vidí presne to, čo majú ostatní.
pub fn beh(beh: u64, krokov: usize, kluce: &dyn Fn() -> Kluce, s: &mut dyn Skuska) {
    let novy =
        |i: usize, t: &str| Klient::novy(kluce(), &format!("p{i}"), Stav::citaj(t).unwrap_or_default());
    let pocitac = |i: usize| Pocitac {
        teraz: 1_766_950_000,
        nahoda: 0x9e37_79b9 + beh * 10 + i as u64,
        ulozeny: String::new(),
    };
    let mut x = 0x1234_5678_9abc_def1 ^ (beh.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut p: Vec<(Klient, Pocitac)> = (0..3).map(|i| (novy(i, ""), pocitac(i))).collect();
    // čo má kto v záznamoch: názov → číslo, ktoré len rastie
    let mut ma: Vec<BTreeMap<String, u64>> = vec![BTreeMap::new(); 3];
    let mut zalohy: Vec<String> = vec![String::new(); 3];
    let mut n = 0;
    s.zalohuj();
    for _ in 0..krokov {
        let i = (dalsie(&mut x) % 3) as usize;
        let nazov = format!("z{}", dalsie(&mut x) % 5);
        let (k, o) = &mut p[i];
        o.teraz += (dalsie(&mut x) % 400) as i64;
        match dalsie(&mut x) % 200 {
            0..=59 => {
                n += 1;
                ma[i].insert(nazov, n);
            }
            60..=69 => drop(ma[i].remove(&nazov)),
            70..=77 => *k = novy(i, &o.ulozeny),
            78 => zalohy[i] = o.ulozeny.clone(),
            79 => *k = novy(i, &zalohy[i]),
            80..=81 => s.zalohuj(),
            82 => s.obnov(),
            83..=84 => s.zabudni(),
            v => {
                s.poruchy(v % 10 == 1, v % 10 == 2, (v % 10 == 3).then(|| odpoved(503, "")));
                k.kolo(s, o, v % 10 == 4);
                s.poruchy(false, false, None);
            }
        }
        dorovnaj(i, k, o, &mut ma[i]);
    }
    for _ in 0..6 {
        for (i, (k, o)) in p.iter_mut().enumerate() {
            o.teraz += 43_200;
            k.kolo(s, o, true);
            dorovnaj(i, k, o, &mut ma[i]);
        }
    }
    for (i, (k, _)) in p.iter().enumerate() {
        assert!(k.odoslane(), "beh {beh}, program {i}");
        let ostatni = (0..3).filter(|j| *j != i);
        let mut caka: Vec<String> =
            ostatni.flat_map(|j| ma[j].iter().map(move |(z, c)| obsah_z(j, z, *c))).collect();
        caka.sort();
        assert_eq!(cudzie(k), caka, "beh {beh}, program {i}");
    }
    assert_eq!(s.zaznamov(), ma.iter().map(BTreeMap::len).sum::<usize>(), "beh {beh}: na serveri nič navyše");
}
