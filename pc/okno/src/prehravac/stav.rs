// SPDX-License-Identifier: Apache-2.0
//! Stav prehrávača pre stránku; opis je v `pc/prehravanie/ROZHRANIE.md`, časť 3.

use super::prikazy::Pomer;
use orchidea_media::json::Json;
use orchidea_media::stopa::DruhStopy;
use orchidea_prehravanie::prehravac::titulky::{je_hore, je_kurzivou, popis};
use orchidea_prehravanie::prehravac::zdrzania::Vynechanie;
use orchidea_prehravanie::prehravac::{Faza, Povod, Stav};
use orchidea_stahovac::prehravanie::{meno_jazyka, meno_zvuku};
use std::time::Instant;

pub fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Objekt(v.into_iter().map(|(k, h)| (k.to_string(), h)).collect())
}

fn text(t: Option<&str>) -> Json {
    t.map_or(Json::Null, Json::from)
}

fn ms(ns: i64) -> Json {
    (ns / 1_000_000).into()
}

/// Čo človek vidí: hrajúce dielo, nastavenie a posledný stav slučky.
#[derive(Debug, Clone)]
pub struct Ohlasene {
    pub co: Option<Json>,
    pub nazov: String,
    pub podnazov: Option<String>,
    pub povod: Povod,
    pub stav: Stav,
    /// kedy stav prišiel; poloha sa od neho dopočíta
    pub kedy: Instant,
    pub hlasitost: f64,
    pub stlmene: bool,
    pub pomer: Pomer,
    pub cela_obrazovka: bool,
}

impl Default for Ohlasene {
    fn default() -> Self {
        Self {
            co: None,
            nazov: String::new(),
            podnazov: None,
            povod: Povod::Subor,
            stav: Stav::default(),
            kedy: Instant::now(),
            hlasitost: 100.0,
            stlmene: false,
            pomer: Pomer::Povodny,
            cela_obrazovka: false,
        }
    }
}

impl Ohlasene {
    /// Začína sa nové dielo. Hlasitosť ostáva, tvar obrazu patril predošlému.
    pub fn nove(&mut self, co: Json) {
        self.nic();
        self.co = Some(co);
        self.stav.faza = Faza::Nacitava;
    }

    pub fn nic(&mut self) {
        let Self { hlasitost, stlmene, cela_obrazovka, .. } = *self;
        *self = Self { hlasitost, stlmene, cela_obrazovka, ..Self::default() };
    }

    /// Po konci a chybe slučka o diele už nič nevie; čo stránka ukazuje, ostane.
    pub fn prijmi(&mut self, mut s: Stav) {
        if s.stopy.is_empty() && matches!(s.faza, Faza::Skoncene | Faza::Chyba(_)) {
            let poloha = self.poloha_ns();
            let predtym = std::mem::take(&mut self.stav);
            (s.poloha_ns, s.trvanie_ns, s.stopy) = (poloha, predtym.trvanie_ns, predtym.stopy);
        }
        (self.stav, self.kedy) = (s, Instant::now());
    }

    /// Vysielanie bez konca, v ktorom sa nedá posúvať.
    fn zivo(&self) -> bool {
        let bez_konca = !self.stav.stopy.is_empty() && self.stav.trvanie_ns.is_none();
        self.povod == Povod::Zive || self.povod == Povod::Siet && bez_konca
    }

    /// Kde sa hrá práve teraz.
    pub fn poloha_ns(&self) -> i64 {
        let s = &self.stav;
        let od = if s.faza == Faza::Hra { self.kedy.elapsed().as_nanos() as i64 } else { 0 };
        (s.poloha_ns + od).min(s.trvanie_ns.unwrap_or(i64::MAX))
    }

    pub fn json(&self) -> Json {
        let s = &self.stav;
        let (slovo, chyba) = match &s.faza {
            Faza::Nic => ("nic", None),
            Faza::Nacitava => ("nacitava", None),
            Faza::Hra => ("hra", None),
            Faza::Pozastavene => ("pozastavene", None),
            Faza::Skoncene => ("skoncene", None),
            Faza::Chyba(e) => ("chyba", Some(e.as_str())),
        };
        let video = s.video.and_then(|v| s.stopy.get(v)?.video);
        let posun_do = s.trvanie_ns.filter(|_| !self.zivo());
        let mut v = vec![
            ("stav", slovo.into()),
            ("co", self.co.clone().unwrap_or(Json::Null)),
            ("nazov", self.nazov.as_str().into()),
            ("podnazov", text(self.podnazov.as_deref())),
            ("zivo", self.zivo().into()),
            ("poloha_ms", ms(self.poloha_ns())),
            ("trvanie_ms", s.trvanie_ns.map_or(Json::Null, ms)),
            ("posun_od_ms", posun_do.map_or(Json::Null, |_| 0i64.into())),
            ("posun_do_ms", posun_do.map_or(Json::Null, ms)),
            ("stopy", self.stopy()),
            ("hlasitost", (self.hlasitost.round() as i64).into()),
            ("stlmene", self.stlmene.into()),
            ("pomer", self.pomer.slovo().into()),
            ("cela_obrazovka", self.cela_obrazovka.into()),
            ("titulky", self.titulky()),
            ("upozornenie", text(s.upozornenie.as_deref())),
            ("pokus", i64::from(s.pokus.max(1)).into()),
        ];
        if let Some(x) = video {
            let hdr = matches!(x.farba.prenos, 16 | 18);
            let rozmer = vec![
                ("sirka", i64::from(x.sirka).into()),
                ("vyska", i64::from(x.vyska).into()),
                ("hdr", hdr.into()),
            ];
            v.push(("obraz", obj(rozmer)));
        }
        if let Some(p) = s.pozadu_ns {
            v.push(("pozadu_ms", ms(p)));
        }
        if let Some(e) = chyba {
            v.push(("chyba", obj(vec![("text", e.into()), ("znova", s.da_sa_znova.into())])));
        }
        obj(v)
    }

    fn stopy(&self) -> Json {
        let s = &self.stav;
        let zvuky = s.stopy.iter().enumerate().filter(|(_, x)| x.druh == DruhStopy::Zvuk).map(|(i, x)| {
            let (meno, podrobnosti) = meno_zvuku(x);
            let v = [("druh", "zvuk".into()), ("oznacena", (s.zvuk == Some(i)).into())];
            (i, meno, podrobnosti, s.posun_zvuku_ns, v.to_vec())
        });
        // titulky, ktoré prehrávač nevie, sa neponúkajú
        let titulky = s.stopy.iter().enumerate().filter_map(|(i, x)| {
            let (podrobnosti, jazyk) = popis(x)?;
            let v = vec![
                ("druh", "titulky".into()),
                ("oznacena", (s.titulky == Some(i)).into()),
                ("vynutene", x.vynutena.into()),
            ];
            Some((i, meno_jazyka(jazyk.as_deref(), x.meno.as_deref()), podrobnosti, s.posun_titulkov_ns, v))
        });
        let riadok =
            |(i, meno, podrobnosti, posun, navyse): (usize, String, String, i64, Vec<(&str, Json)>)| {
                let mut v = vec![
                    ("id", (i as i64).into()),
                    ("meno", meno.into()),
                    ("podrobnosti", podrobnosti.into()),
                    ("posun_ms", ms(posun)),
                ];
                v.extend(navyse);
                obj(v)
            };
        Json::Pole(zvuky.chain(titulky).map(riadok).collect())
    }

    fn titulky(&self) -> Json {
        let veta = |t: &orchidea_media::titulky::Titulok| {
            obj(vec![
                ("od_ms", ms(t.od_ns)),
                ("do_ms", ms(t.do_ns)),
                ("text", t.text().into()),
                ("kurziva", je_kurzivou(t).into()),
                ("poloha", if je_hore(t) { "hore" } else { "dole" }.into()),
            ])
        };
        Json::Pole(self.stav.texty.iter().map(veta).collect())
    }

    /// Podrobnosti pre okno Údaje; len na požiadanie.
    pub fn udaje(&self) -> Json {
        let s = &self.stav;
        let desatinne = |us: u64| Json::Cislo(format!("{:.1}", us as f64 / 1000.0));
        let cislo = |n: u64| Json::from(n as i64);
        obj(vec![
            ("dekoduje_karta", s.dekoduje_karta.into()),
            ("karta_zlyhala", text(s.karta_zlyhala.as_deref())),
            ("zobrazenych", cislo(s.pocty.zobrazenych)),
            ("vynechanych", cislo(s.pocty.vynechanych)),
            ("prerusenia_zvuku", cislo(s.pocty.podteceni.into())),
            ("dekodovanie_ms", desatinne(s.pocty.dekodovanie_us)),
            ("kreslenie_ms", desatinne(s.pocty.kreslenie_us)),
            ("vynechane", miesta(&s.vynechania)),
            ("prerusenia", miesta(&s.prerusenia)),
        ])
    }
}

/// Miesta, kde obraz niečo vynechal alebo stíchol zvuk, od najnovšieho.
fn miesta(v: &[Vynechanie]) -> Json {
    let miesto = |v: &Vynechanie| {
        obj(vec![
            ("poloha_ms", ms(v.poloha_ns)),
            ("kolko", i64::from(v.snimok).into()),
            ("dovod", v.dovod.text().into()),
            ("medzera_ms", i64::from(v.medzera_ms).into()),
        ])
    };
    Json::Pole(v.iter().rev().map(miesto).collect())
}
