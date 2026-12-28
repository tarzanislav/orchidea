//! Skúšobná služba „výmena“ v pamäti, správa sa podľa dohody s Prometeom. Používajú ju aj skúšky programu.

#![allow(dead_code)]

pub mod nahoda;

use std::collections::BTreeMap;

use orchidea_vymena::{Kluce, Metoda, Odpoved, Poradie, Sluzba, Volanie};

/// Najviac záznamov na strane (skutočná služba 50) – málo, aby sa skúšalo stránkovanie.
const STRANA: usize = 3;

#[derive(Debug, Clone, Default)]
pub struct Domacnost {
    pub cislo: u64,
    pub zaznamy: BTreeMap<String, (u64, String, u64)>,
    pub zmazane: BTreeMap<String, u64>,
    /// po toto číslo zmeny si server zmazané mená už nepamätá
    pub zabudnute: u64,
}

#[derive(Debug, Default)]
pub struct Server {
    pub pristup: String,
    pub d: Option<Domacnost>,
    pub zrusena: bool,
    pub zapisov: usize,
    pub volani: usize,
    /// ďalšia odpoveď namiesto spracovania
    pub dalej: Option<Odpoved>,
    /// spracuje, ale odpoveď sa stratí
    pub strat_odpoved: bool,
    pub bez_siete: bool,
}

pub fn odpoved(stav: u16, telo: impl Into<String>) -> Odpoved {
    Odpoved { stav, pockaj_s: None, telo: telo.into() }
}

impl Server {
    pub fn nova(k: &Kluce) -> Server {
        Server { pristup: k.pristup(), d: Some(Domacnost::default()), ..Server::default() }
    }

    pub fn spracuj(&mut self, v: &Volanie<'_>) -> Odpoved {
        let hlavicka = |k: &str| v.hlavicka.as_ref().filter(|h| h.0 == k).map(|h| h.1.as_str());
        if v.metoda == Metoda::Post {
            assert_eq!(v.cesta, "/domacnost");
            return match (hlavicka("Zakladaci-Secret"), &self.d) {
                (Some("spravny"), None) => {
                    (self.pristup, self.d) = (v.pristup.clone(), Some(Domacnost::default()));
                    odpoved(201, "")
                }
                (Some("spravny"), Some(_)) => odpoved(409, ""),
                _ => odpoved(404, ""),
            };
        }
        if self.zrusena {
            return odpoved(410, "");
        }
        let Some(d) = self.d.as_mut().filter(|_| v.pristup == self.pristup) else { return odpoved(404, "") };
        match (v.metoda, v.cesta.strip_prefix("/zaznam/")) {
            (Metoda::Put, Some(m)) => {
                let poradie = Poradie::z_textu(hlavicka("Poradie").unwrap()).unwrap().cislo();
                let obal = v.telo.unwrap();
                assert!(obal.len() <= 131_072 && m.len() == 22);
                match d.zaznamy.get(m) {
                    Some((p, o, c)) if *p == poradie && o == obal => {
                        odpoved(200, format!("{{\"cislo\":{c}}}"))
                    }
                    Some((p, ..)) if *p >= poradie => odpoved(409, format!("{{\"poradie\":{p}}}")),
                    _ => {
                        self.zapisov += 1;
                        d.cislo += 1;
                        d.zmazane.remove(m);
                        d.zaznamy.insert(m.into(), (poradie, obal.into(), d.cislo));
                        odpoved(200, format!("{{\"cislo\":{}}}", d.cislo))
                    }
                }
            }
            (Metoda::Delete, Some(m)) => {
                if d.zaznamy.remove(m).is_some() {
                    d.cislo += 1;
                    d.zmazane.insert(m.into(), d.cislo);
                }
                odpoved(200, "")
            }
            (Metoda::Delete, None) => {
                self.zrusena = true;
                odpoved(200, "")
            }
            (Metoda::Get, None) => {
                let od = v.cesta.strip_prefix("/zmeny?od=").unwrap();
                let (od, vsetko) = od.strip_suffix("&vsetko=1").map_or((od, false), |o| (o, true));
                let od: u64 = od.parse().unwrap();
                assert!(vsetko || od > 0, "čítanie od začiatku má vsetko=1");
                if od > d.cislo || !vsetko && od < d.zabudnute {
                    let t = r#"{"zaznamy":[],"zmazane":[],"cislo":0,"dalsie":true,"nacitaj_vsetko":true}"#;
                    return odpoved(200, t);
                }
                let mut zmeny: Vec<(u64, bool, String)> = Vec::new();
                for (m, (p, o, c)) in d.zaznamy.iter().filter(|z| z.1.2 > od) {
                    zmeny.push((
                        *c,
                        true,
                        format!(r#"{{"meno":"{m}","poradie":{p},"cislo":{c},"obal":"{o}"}}"#),
                    ));
                }
                for (m, c) in d.zmazane.iter().filter(|z| *z.1 > od) {
                    zmeny.push((*c, false, format!(r#"{{"meno":"{m}","cislo":{c}}}"#)));
                }
                zmeny.sort();
                let dalsie = zmeny.len() > STRANA;
                zmeny.truncate(STRANA);
                let cislo = if dalsie { zmeny.last().unwrap().0 } else { d.cislo };
                let cast = |z: bool| {
                    zmeny.iter().filter(|x| x.1 == z).map(|x| x.2.as_str()).collect::<Vec<_>>().join(",")
                };
                odpoved(
                    200,
                    format!(
                        r#"{{"zaznamy":[{}],"zmazane":[{}],"cislo":{cislo},"dalsie":{dalsie},"nacitaj_vsetko":false}}"#,
                        cast(true),
                        cast(false)
                    ),
                )
            }
            _ => panic!("neznáme volanie {v:?}"),
        }
    }
}

impl Sluzba for Server {
    fn volaj(&mut self, v: &Volanie<'_>) -> Option<Odpoved> {
        self.volani += 1;
        if self.bez_siete {
            return None;
        }
        if let Some(o) = self.dalej.take() {
            return Some(o);
        }
        let o = self.spracuj(v);
        (!std::mem::take(&mut self.strat_odpoved)).then_some(o)
    }
}
