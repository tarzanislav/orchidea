// SPDX-License-Identifier: Apache-2.0
//! Stav prehrávača pre stránku; opis je v `pc/prehravanie/ROZHRANIE.md`, časť 3.

use super::prikazy::{NAJVIAC_HLASITOST, Pomer};
use super::riadic::Pripravena;
use orchidea_media::json::Json;
use orchidea_media::stopa::DruhStopy;
use orchidea_prehravanie::prehravac::titulky::{je_hore, je_kurzivou, popis};
use orchidea_prehravanie::prehravac::zdrzania::Vynechanie;
use orchidea_prehravanie::prehravac::{Faza, Povod, Stav};
use orchidea_prehravanie::vystup::Farby;
use orchidea_stahovac::prehravanie::{Sused, meno_jazyka, meno_zvuku};
use std::time::{Duration, Instant};

pub fn obj(v: Vec<(&str, Json)>) -> Json {
    Json::Objekt(v.into_iter().map(|(k, h)| (k.to_string(), h)).collect())
}

fn text(t: Option<&str>) -> Json {
    t.map_or(Json::Null, Json::from)
}

fn ms(ns: i64) -> Json {
    (ns / 1_000_000).into()
}

/// Nastavený časovač vypnutia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vypnut {
    O(Instant),
    PoDieli,
}

impl Vypnut {
    /// Koľko začatých minút zostáva a o koľko sa to číslo zmení. `None` = po diele.
    pub fn zostava(self, teraz: Instant) -> Option<(u64, Duration)> {
        let Self::O(kedy) = self else { return None };
        let z = kedy.saturating_duration_since(teraz);
        let min = z.as_millis().div_ceil(60_000) as u64;
        Some((min, z.saturating_sub(Duration::from_secs(60 * min.saturating_sub(1)))))
    }
}

fn v_ns(ms: u64) -> i64 {
    i64::try_from(ms).unwrap_or(0).saturating_mul(1_000_000)
}

fn v_ns_usek((od, po): (u64, u64)) -> (i64, i64) {
    (v_ns(od), v_ns(po))
}

fn usek(u: Option<(i64, i64)>) -> Json {
    u.map_or(Json::Null, |(od, po)| obj(vec![("od_ms", ms(od)), ("do_ms", ms(po))]))
}

fn sused(s: Option<&Sused>) -> Json {
    s.map_or(Json::Null, |s| obj(vec![("nazov", s.nazov.as_str().into())]))
}

/// Nastavenie, ktoré platí pre každé dielo a prežije zatvorenie programu.
#[derive(Debug, Clone, PartialEq)]
pub struct Zvyky {
    pub hlasitost: f64,
    pub stlmene: bool,
    pub vyrovnat: bool,
    pub orezat: bool,
    /// označenie výstupu zvuku; `None` = predvolený
    pub vystup: Option<String>,
}

impl Default for Zvyky {
    fn default() -> Self {
        Self { hlasitost: 100.0, stlmene: false, vyrovnat: false, orezat: false, vystup: None }
    }
}

impl Zvyky {
    /// Prvý riadok je `hlasitosť stlmené`, ďalšie `názov=hodnota`; čo je poškodené, ostane predvolené.
    pub fn nacitaj(t: &str) -> Self {
        let mut z = Self::default();
        let mut prvy = t.lines().next().unwrap_or_default().split_whitespace();
        if let Some(h) = prvy.next().and_then(|h| h.parse().ok())
            && (0.0..=NAJVIAC_HLASITOST).contains(&h)
        {
            z.hlasitost = h;
        }
        z.stlmene = prvy.next() == Some("1");
        for (nazov, hodnota) in t.lines().filter_map(|r| r.split_once('=')) {
            match nazov {
                "vyrovnat" => z.vyrovnat = hodnota == "1",
                "orezat" => z.orezat = hodnota == "1",
                "vystup" => z.vystup = Some(hodnota.to_string()).filter(|h| !h.is_empty()),
                _ => {}
            }
        }
        z
    }

    pub fn zapis(&self) -> String {
        let c = u8::from;
        format!(
            "{} {}\nvyrovnat={}\norezat={}\nvystup={}\n",
            self.hlasitost,
            c(self.stlmene),
            c(self.vyrovnat),
            c(self.orezat),
            self.vystup.as_deref().unwrap_or_default()
        )
    }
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
    pub zvyky: Zvyky,
    pub pomer: Pomer,
    pub cela_obrazovka: bool,
    pub predosly: Option<Sused>,
    pub dalsi: Option<Sused>,
    /// kde v zázname je relácia; okolo nej je kúsok vysielania navyše
    pub cast_ms: Option<(u64, u64)>,
    /// úvod a záver od servera; bez nich platia kapitoly súboru
    pub uvod: Option<(u64, u64)>,
    pub zaver: Option<(u64, u64)>,
    pub vypnut: Option<Vypnut>,
    /// skladby, ktoré má slučka vopred; ukáže sa tá, ktorá zaznie
    pub pripravene: Vec<Pripravena>,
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
            zvyky: Zvyky::default(),
            pomer: Pomer::Povodny,
            cela_obrazovka: false,
            predosly: None,
            dalsi: None,
            cast_ms: None,
            uvod: None,
            zaver: None,
            vypnut: None,
            pripravene: Vec::new(),
        }
    }
}

impl Ohlasene {
    /// Začína sa nové dielo. Hlasitosť a ostatné zvyky ostávajú, tvar obrazu patril predošlému.
    pub fn nove(&mut self, co: Json) {
        // časovač „po tomto diele“ skončeným dielom splnil, čo mal; kým dielo hrá, platí pre to, na ktoré človek prešiel
        if self.stav.faza == Faza::Skoncene {
            self.zrus_po_dieli();
        }
        self.nic();
        self.co = Some(co);
        self.stav.faza = Faza::Nacitava;
    }

    pub fn nic(&mut self) {
        let Self { cela_obrazovka, vypnut, .. } = *self;
        let zvyky = std::mem::take(&mut self.zvyky);
        *self = Self { zvyky, cela_obrazovka, vypnut, ..Self::default() };
    }

    /// Človek prehrávanie zastavil. Časovač na minúty ide ďalej, môže si pustiť niečo iné.
    pub fn zastavene(&mut self) {
        self.zrus_po_dieli();
        self.nic();
    }

    pub fn zrus_po_dieli(&mut self) {
        self.vypnut = self.vypnut.filter(|v| *v != Vypnut::PoDieli);
    }

    /// Po konci a chybe slučka o diele už nič nevie; čo stránka ukazuje, ostane.
    pub fn prijmi(&mut self, mut s: Stav) {
        if s.stopy.is_empty() && matches!(s.faza, Faza::Skoncene | Faza::Chyba(_)) {
            let poloha = self.poloha_ns();
            let predtym = std::mem::take(&mut self.stav);
            (s.poloha_ns, s.trvanie_ns) = (poloha, predtym.trvanie_ns);
            (s.stopy, s.kapitoly) = (predtym.stopy, predtym.kapitoly);
        }
        (self.stav, self.kedy) = (s, Instant::now());
    }

    /// Vysielanie bez konca, v ktorom sa nedá posúvať.
    pub fn zivo(&self) -> bool {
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
            ("snimka_od_ms", s.snimka_ns.map_or(Json::Null, ms)),
            ("trvanie_ms", s.trvanie_ns.map_or(Json::Null, ms)),
            ("posun_od_ms", posun_do.map_or(Json::Null, |_| 0i64.into())),
            ("posun_do_ms", posun_do.map_or(Json::Null, ms)),
            ("relacia", usek(self.cast_ms.map(v_ns_usek))),
            ("stopy", self.stopy()),
            ("hlasitost", (self.zvyky.hlasitost.round() as i64).into()),
            ("stlmene", self.zvyky.stlmene.into()),
            ("vyrovnanie", self.zvyky.vyrovnat.into()),
            ("orezanie", self.zvyky.orezat.into()),
            ("vystup", text(self.zvyky.vystup.as_deref())),
            ("pomer", self.pomer.slovo().into()),
            ("cela_obrazovka", self.cela_obrazovka.into()),
            ("titulky", self.titulky()),
            ("kapitoly", self.kapitoly()),
            ("uvod", usek(self.uvod.map(v_ns_usek).or(s.kapitoly.uvod))),
            ("zaver", usek(self.zaver.map(v_ns_usek).or(s.kapitoly.zaver))),
            ("predosly", sused(self.predosly.as_ref())),
            ("dalsi", sused(self.dalsi.as_ref())),
            ("vypnut_o", self.vypnut_o()),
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

    fn kapitoly(&self) -> Json {
        let v = self.stav.kapitoly.zoznam.iter().enumerate().map(|(i, k)| {
            let nazov = k.nazov.clone().unwrap_or_else(|| format!("Kapitola {}", i + 1));
            obj(vec![("od_ms", ms(k.od_ns)), ("nazov", nazov.into())])
        });
        Json::Pole(v.collect())
    }

    fn vypnut_o(&self) -> Json {
        self.vypnut.map_or(Json::Null, |v| {
            let zostava = v.zostava(Instant::now());
            obj(vec![
                ("zostava_min", zostava.map_or(Json::Null, |z| z.0.into())),
                ("po_dieli", zostava.is_none().into()),
            ])
        })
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
        let obraz = s.obraz.map_or(Json::Null, |o| {
            let (farby, jas) = match o.farby {
                Farby::Bezne => ("bezne", None),
                Farby::Hdr10 { jas } => ("hdr10", Some(jas)),
                Farby::Hlg => ("hlg", None),
            };
            obj(vec![
                ("sirka", i64::from(o.rozmer.0).into()),
                ("vyska", i64::from(o.rozmer.1).into()),
                ("bitov", i64::from(o.bitov).into()),
                ("farby", farby.into()),
                ("jas", jas.map_or(Json::Null, |j| i64::from(j).into())),
                ("na_hdr", o.na_hdr.map_or(Json::Null, |j| i64::from(j).into())),
                (
                    "orezany",
                    o.orezany.map_or(Json::Null, |(s, v)| {
                        obj(vec![("sirka", i64::from(s).into()), ("vyska", i64::from(v).into())])
                    }),
                ),
            ])
        });
        obj(vec![
            ("obraz", obraz),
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
