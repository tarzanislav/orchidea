//! **Kde človek prestal pozerať** – presné miesto podľa položky (film, diel, relácia z archívu). Stav titulu spoločný
//! s inými programami ([`crate::tituly`]) vie len podiel a len pri filme alebo časti s číslom.
//!
//! V rovnakom súbore bez polohy je aj **História** ([`HISTORIA`]): čo človek pozeral a kedy naposledy.

use crate::pamat::{riadok_textom, riadok_z_textu, vymen};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const MIESTA: &str = "miesta.txt";
pub const HISTORIA: &str = "historia.txt";
/// Pri strope odídu najstaršie.
const NAJVIAC: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Miesto {
    pub poloha_ms: u64,
    pub kedy: i64,
}

#[derive(Debug)]
pub struct Miesta {
    subor: PathBuf,
    v: BTreeMap<String, Miesto>,
}

impl Miesta {
    pub fn nacitaj(pamat: &Path, subor: &str) -> Miesta {
        let subor = pamat.join(subor);
        let mut v = BTreeMap::new();
        for r in std::fs::read_to_string(&subor).unwrap_or_default().lines() {
            if let [k, poloha, kedy] = riadok_z_textu(r).as_slice()
                && let (Ok(poloha_ms), Ok(kedy)) = (poloha.parse(), kedy.parse())
            {
                v.insert(k.clone(), Miesto { poloha_ms, kedy });
            }
        }
        Miesta { subor, v }
    }

    pub fn miesto(&self, kluc: &str) -> Option<Miesto> {
        self.v.get(kluc).copied()
    }

    /// Zapamätá miesto, `None` ho zabudne. Neúspešný zápis sa zopakuje pri ďalšej zmene.
    pub fn zmen(&mut self, kluc: &str, m: Option<Miesto>) {
        let predtym = match m {
            Some(m) => self.v.insert(kluc.into(), m),
            None => self.v.remove(kluc),
        };
        if predtym != m {
            self.uloz();
        }
    }

    /// Kľúče s predponou (bez nej) od najnovšieho.
    pub fn najnovsie(&self, predpona: &str) -> Vec<&str> {
        let mut v: Vec<(i64, &str)> =
            self.v.iter().filter_map(|(k, m)| Some((m.kedy, k.strip_prefix(predpona)?))).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.0));
        v.into_iter().map(|x| x.1).collect()
    }

    pub fn zabudni(&mut self, predpona: &str) {
        self.v.retain(|k, _| !k.starts_with(predpona));
        self.uloz();
    }

    fn uloz(&mut self) {
        while self.v.len() > NAJVIAC {
            let Some(k) = self.v.iter().min_by_key(|x| x.1.kedy).map(|x| x.0.clone()) else { break };
            self.v.remove(&k);
        }
        let riadok = |(k, m): (&String, &Miesto)| {
            riadok_textom(&[k.clone(), m.poloha_ms.to_string(), m.kedy.to_string()]) + "\n"
        };
        let t: String = self.v.iter().map(riadok).collect();
        if let Some(d) = self.subor.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = vymen(&self.subor, &t);
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn miesta_ostanu_po_spusteni() {
        let d = std::env::temp_dir().join(format!("orchidea-miesta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut m = Miesta::nacitaj(&d, MIESTA);
        let x = |poloha_ms, kedy| Some(Miesto { poloha_ms, kedy });
        for i in 0..NAJVIAC as i64 + 5 {
            m.zmen(&format!("k{i}"), x(1, 100 + i));
        }
        m.zmen("k7", x(734_000, 5000));
        m.zmen("k8", None);
        let mut m = Miesta::nacitaj(&d, MIESTA);
        assert_eq!((m.v.len(), m.miesto("k4"), m.miesto("k8")), (NAJVIAC - 1, None, None));
        assert_eq!(m.miesto("k7"), x(734_000, 5000));
        assert_eq!(m.najnovsie("k")[..2], ["7", "1004"]);
        m.zabudni("k1");
        let m = Miesta::nacitaj(&d, MIESTA);
        assert_eq!((m.miesto("k1004"), m.miesto("k7")), (None, x(734_000, 5000)));
        let _ = std::fs::remove_dir_all(&d);
    }
}
