//! **Rýchlopočty** (H436, kap. 2.4) – prvá kvízová hra na rámci: príklady podľa profilu, odpoveď výberom A–D
//! (aj číslicami 1–4). Zlé možnosti sú **typické chyby** (zabudnutý prenos alebo požičanie, zámena operácie,
//! o jedno vedľa, zlé poradie operácií), aby kvíz učil, nie len hádal. Generátor je vlastný a deterministický
//! (rovnaké semienko = rovnaké príklady; semienko dáva hostiteľ).
//!
//! | Profil | Príklady |
//! |---|---|
//! | Pokojné tempo | sčítanie a odčítanie do 20, 3 možnosti, bez času |
//! | Základ | sčítanie a odčítanie do 100, násobilka |
//! | Pokročilé | násobenie dvojciferného jednociferným, delenie bez zvyšku, poradie operácií, záporné čísla |
//! | Expert | k tomu druhé mocniny a mocniny dvoch, zátvorky |

use super::casovac::VolbaCasu;
use super::kviz::{Kviz, OdozvaKvizu, Uloha};
use super::profil::Profil;
use super::ramec::Faza;
use crate::kreslenie::Vzhlad;
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

/// Počet príkladov v hre a normálny čas na príklad (ms).
pub const PRIKLADOV: usize = 10;
pub const CAS_PRIKLADU_MS: u32 = 15_000;

/// Vlastný generátor xorshift64* (Marsaglia 2003, Vigna 2016).
pub(super) struct Nahoda(u64);

impl Nahoda {
    pub(super) fn nova(semienko: u64) -> Nahoda {
        Nahoda(semienko.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(super) fn dalsie(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Celé číslo od `od` po `po` vrátane.
    fn od_po(&mut self, od: i64, po: i64) -> i64 {
        od + (self.dalsie() % (po - od + 1) as u64) as i64
    }
}

/// Číslo na obrazovku (mínus ako „–“, písmo nemá U+2212).
fn cislo(n: i64) -> String {
    if n < 0 { format!("–{}", -n) } else { n.to_string() }
}

/// Súčet bez prenosu (typická chyba): číslice po rádoch mod 10.
fn bez_prenosu(a: i64, b: i64) -> i64 {
    let (mut a, mut b, mut r, mut rad) = (a, b, 0, 1);
    while a > 0 || b > 0 {
        r += ((a % 10 + b % 10) % 10) * rad;
        a /= 10;
        b /= 10;
        rad *= 10;
    }
    r
}

/// Rozdiel bez požičania (typická chyba): po rádoch |číslica − číslica|.
fn bez_pozicania(a: i64, b: i64) -> i64 {
    let (mut a, mut b, mut r, mut rad) = (a, b, 0, 1);
    while a > 0 || b > 0 {
        r += (a % 10 - b % 10).abs() * rad;
        a /= 10;
        b /= 10;
        rad *= 10;
    }
    r
}

/// Druh príkladu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Druh {
    Scitanie,
    Odcitanie,
    Nasobenie,
    Delenie,
    Poradie,
    Mocnina,
    Zatvorky,
}

/// Jeden príklad: zadanie, výsledok, typické chyby a vysvetlenie.
fn priklad(n: &mut Nahoda, profil: Profil, j: Jazyk) -> (String, i64, Vec<i64>, String) {
    let druhy: &[Druh] = match profil {
        Profil::PokojneTempo => &[Druh::Scitanie, Druh::Odcitanie],
        Profil::Zaklad => &[Druh::Scitanie, Druh::Odcitanie, Druh::Nasobenie],
        Profil::Pokrocile => &[Druh::Nasobenie, Druh::Delenie, Druh::Poradie, Druh::Odcitanie],
        Profil::Expert => &[Druh::Nasobenie, Druh::Delenie, Druh::Poradie, Druh::Mocnina, Druh::Zatvorky],
    };
    let druh = druhy[n.od_po(0, druhy.len() as i64 - 1) as usize];
    // delenie: dvojbodka v SR a ČR, ÷ v angličtine
    let delene = if j == Jazyk::En { "÷" } else { ":" };
    match druh {
        Druh::Scitanie => {
            let max = if profil == Profil::PokojneTempo { 20 } else { 100 };
            let a = n.od_po(1, max - 1);
            let b = n.od_po(1, max - a);
            let v = a + b;
            (
                format!("{a} + {b} = ?"),
                v,
                vec![bez_prenosu(a, b), v + 1, v - 1, v + 10, (a - b).abs()],
                format!("{a} + {b} = {v}"),
            )
        }
        Druh::Odcitanie => {
            if profil == Profil::Pokrocile && n.od_po(0, 2) == 0 {
                // záporný výsledok
                let a = n.od_po(1, 20);
                let b = n.od_po(a + 1, a + 20);
                let v = a - b;
                return (
                    format!("{a} – {b} = ?"),
                    v,
                    vec![b - a, v - 1, v + 1, a + b],
                    format!("{a} – {b} = {}", cislo(v)),
                );
            }
            let max = if profil == Profil::PokojneTempo { 20 } else { 100 };
            let a = n.od_po(2, max);
            let b = n.od_po(1, a - 1);
            let v = a - b;
            (
                format!("{a} – {b} = ?"),
                v,
                vec![bez_pozicania(a, b), v + 1, v - 1, v + 10, a + b],
                format!("{a} – {b} = {v}"),
            )
        }
        Druh::Nasobenie => {
            let (a, b) = if profil == Profil::Zaklad {
                (n.od_po(2, 10), n.od_po(2, 10))
            } else {
                (n.od_po(11, 99), n.od_po(2, 9))
            };
            let v = a * b;
            (
                format!("{a} × {b} = ?"),
                v,
                vec![a * (b + 1), (a + 1) * b, a + b, v + 10, v - a],
                format!("{a} × {b} = {v}"),
            )
        }
        Druh::Delenie => {
            let b = n.od_po(2, 10);
            let q = n.od_po(2, 12);
            let a = b * q;
            (format!("{a} {delene} {b} = ?"), q, vec![q + 1, q - 1, a - b, q * 2], format!("{b} × {q} = {a}"))
        }
        Druh::Poradie => {
            let (a, b, c) = (n.od_po(1, 20), n.od_po(2, 9), n.od_po(2, 9));
            let v = a + b * c;
            let preco = texty::text(j, "hry.rychlopocty.poradie")
                .replace("{nasobenie}", &format!("{b} × {c} = {}", b * c))
                .replace("{scitanie}", &format!("{a} + {} = {v}", b * c));
            (format!("{a} + {b} × {c} = ?"), v, vec![(a + b) * c, a + b + c, v + 1, a * b + c], preco)
        }
        Druh::Mocnina => {
            if n.od_po(0, 1) == 0 {
                let a = n.od_po(3, 20);
                let v = a * a;
                // písmo nemá horný index – mocnina slovom
                let z = texty::text(j, "hry.rychlopocty.stvorec").replace("{a}", &a.to_string());
                (z, v, vec![2 * a, v + 1, (a + 1) * (a + 1), v - a], format!("{a} × {a} = {v}"))
            } else {
                let e = n.od_po(3, 10);
                let v = 1i64 << e;
                let z = texty::text(j, "hry.rychlopocty.mocnina2").replace("{e}", &e.to_string());
                let nasobky = vec!["2"; e as usize].join(" × ");
                (z, v, vec![2 * e, v / 2, v * 2, v + 2], format!("{nasobky} = {v}"))
            }
        }
        Druh::Zatvorky => {
            let (a, b, c) = (n.od_po(2, 15), n.od_po(2, 15), n.od_po(2, 9));
            let v = (a + b) * c;
            let preco = texty::text(j, "hry.rychlopocty.zatvorky")
                .replace("{zatvorka}", &format!("{a} + {b} = {}", a + b))
                .replace("{nasobenie}", &format!("{} × {c} = {v}", a + b));
            (format!("({a} + {b}) × {c} = ?"), v, vec![a + b * c, (a + b) + c, v + c, a * c + b], preco)
        }
    }
}

/// Príklady pre profil: `pocet` úloh s 3 (Pokojné tempo) alebo 4 možnosťami, správna na náhodnom mieste.
pub fn ulohy(profil: Profil, semienko: u64, pocet: usize, j: Jazyk) -> Vec<Uloha> {
    let mut n = Nahoda::nova(semienko);
    let moznosti = profil.moznosti();
    let mut v = Vec::with_capacity(pocet);
    let mut zadania = std::collections::BTreeSet::new();
    let mut pokusy = 0;
    while v.len() < pocet && pokusy < 100 * pocet {
        pokusy += 1;
        let (zadanie, vysledok, chyby, preco) = priklad(&mut n, profil, j);
        if !zadania.insert(zadanie.clone()) {
            continue; // rovnaký príklad dvakrát nie
        }
        let bez_zapornych = !matches!(profil, Profil::Pokrocile | Profil::Expert);
        let mut zle: Vec<i64> = Vec::new();
        // typické chyby, potom čísla okolo výsledku (+1, −1, +2, −2 …), ak by chýbali
        for c in chyby.into_iter().chain((1..).flat_map(|d| [vysledok + d, vysledok - d])) {
            if zle.len() + 1 >= moznosti {
                break;
            }
            if c != vysledok && !zle.contains(&c) && (!bez_zapornych || c >= 0) {
                zle.push(c);
            }
        }
        let miesto = n.od_po(0, moznosti as i64 - 1) as usize;
        let mut cisla = zle;
        cisla.insert(miesto, vysledok);
        v.push(Uloha {
            zadanie,
            moznosti: cisla.iter().map(|&c| cislo(c)).collect(),
            spravna: miesto,
            preco,
        });
    }
    v
}

/// Hra Rýchlopočty: kvíz s príkladmi; „znova“ dá nové príklady (semienko + 1).
#[derive(Clone, Debug)]
pub struct Rychlopocty {
    kviz: Kviz,
    profil: Profil,
    semienko: u64,
}

impl Rychlopocty {
    pub fn nova(
        st: StupnicaTv,
        profil: Profil,
        semienko: u64,
        volba_casu: VolbaCasu,
        j: Jazyk,
    ) -> Rychlopocty {
        let kviz = Kviz::novy(
            st,
            texty::text(j, "hry.rychlopocty.nazov").to_string(),
            texty::text(j, "hry.rychlopocty.pravidla").to_string(),
            ulohy(profil, semienko, PRIKLADOV, j),
            profil,
            CAS_PRIKLADU_MS,
            volba_casu,
        );
        Rychlopocty { kviz, profil, semienko }
    }

    pub fn kviz(&self) -> &Kviz {
        &self.kviz
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> OdozvaKvizu {
        // na výsledku nie je pauza (Späť hru opustí), OK = znova s novými príkladmi
        let znova = self.kviz.faza() == Faza::Vysledok && k == Kluc::Ok;
        let o = self.kviz.kluc(k, j);
        if znova {
            self.semienko = self.semienko.wrapping_add(1);
            self.kviz.nastav_ulohy(ulohy(self.profil, self.semienko, PRIKLADOV, j));
        }
        o
    }

    pub fn tik(&mut self, ms: u32) -> OdozvaKvizu {
        self.kviz.tik(ms)
    }

    pub fn potrebuje_tiky(&self) -> bool {
        self.kviz.potrebuje_tiky()
    }

    pub fn kresli(&self, v: &Vzhlad, mierka: f32) -> Kreslic {
        self.kviz.kresli(v, mierka)
    }

    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.kviz.kresli_pauzu(v, mierka)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Vypočíta zadanie „… = ?“ (len tvary z generátora).
    fn vypocitaj(z: &str) -> i64 {
        let cisla: Vec<i64> = z.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse().ok()).collect();
        if z.contains("mocnina") || z.contains("squared") {
            return cisla[0] * cisla[0];
        }
        if z.contains(" na ") || z.contains("power") {
            return 1 << cisla[1];
        }
        let z = z.trim_end_matches(" = ?").replace('–', "-").replace([':', '÷'], "/").replace('×', "*");
        if let Some(rest) = z.strip_prefix('(') {
            let (vnutro, za) = rest.split_once(')').unwrap();
            let (a, b) = vnutro.split_once(" + ").unwrap();
            let c: i64 = za.trim().trim_start_matches("* ").parse().unwrap();
            return (a.parse::<i64>().unwrap() + b.parse::<i64>().unwrap()) * c;
        }
        let t: Vec<&str> = z.split(' ').collect();
        let c = |s: &str| s.parse::<i64>().unwrap();
        match t[..] {
            [a, "+", b, "*", d] => c(a) + c(b) * c(d),
            [a, "+", b] => c(a) + c(b),
            [a, "-", b] => c(a) - c(b),
            [a, "*", b] => c(a) * c(b),
            [a, "/", b] => c(a) / c(b),
            _ => panic!("{z}"),
        }
    }

    #[test]
    fn spravna_odpoved_je_spravna_a_moznosti_su_rozne() {
        for p in Profil::VSETKY {
            for j in Jazyk::VSETKY {
                for semienko in 0..60 {
                    let u = ulohy(p, semienko, PRIKLADOV, j);
                    assert_eq!(u.len(), PRIKLADOV, "{p:?}");
                    for x in &u {
                        assert_eq!(x.moznosti.len(), p.moznosti(), "{p:?} {}", x.zadanie);
                        let v = vypocitaj(&x.zadanie);
                        assert_eq!(x.moznosti[x.spravna], cislo(v), "{p:?} {}", x.zadanie);
                        let mut m = x.moznosti.clone();
                        m.sort();
                        m.dedup();
                        assert_eq!(m.len(), x.moznosti.len(), "{p:?} {}: {:?}", x.zadanie, x.moznosti);
                        if matches!(p, Profil::PokojneTempo | Profil::Zaklad) {
                            assert!(
                                x.moznosti.iter().all(|s| !s.starts_with('–')),
                                "{p:?}: bez záporných {:?}",
                                x.moznosti
                            );
                            assert!(v <= 100, "{p:?}: {}", x.zadanie);
                        }
                        if p == Profil::PokojneTempo {
                            assert!(v <= 20, "{}", x.zadanie);
                        }
                    }
                }
            }
        }
        // každý znak zadaní, možností a vysvetlení je v písme
        let pismo = orchidea_pismo::Pismo::stonka();
        for p in Profil::VSETKY {
            for j in Jazyk::VSETKY {
                for x in ulohy(p, 3, 40, j) {
                    for t in std::iter::once(&x.zadanie).chain(&x.moznosti).chain(std::iter::once(&x.preco)) {
                        assert!(
                            t.chars().all(|c| c.is_whitespace() || pismo.ma(c)),
                            "{p:?} {j:?}: znak mimo písma v „{t}“"
                        );
                    }
                }
            }
        }
        // rovnaké semienko = rovnaké príklady, správna na rôznych miestach
        assert_eq!(ulohy(Profil::Zaklad, 5, 10, Jazyk::Sk), ulohy(Profil::Zaklad, 5, 10, Jazyk::Sk));
        let miesta: std::collections::BTreeSet<usize> =
            (0..20).flat_map(|s| ulohy(Profil::Zaklad, s, 10, Jazyk::Sk)).map(|u| u.spravna).collect();
        assert_eq!(miesta.len(), 4);
    }

    #[test]
    fn typicke_chyby() {
        assert_eq!(bez_prenosu(38, 47), 75, "zabudnutý prenos: 8+7=15 → 5, 3+4=7");
        assert_eq!(bez_pozicania(52, 37), 25, "zabudnuté požičanie: |2−7|=5, |5−3|=2");
        let mut n = Nahoda::nova(1);
        let (z, v, chyby, _) = (0..200)
            .map(|_| priklad(&mut n, Profil::Pokrocile, Jazyk::Sk))
            .find(|(z, ..)| z.contains(" + ") && z.contains('×'))
            .unwrap();
        let t: Vec<i64> =
            z.trim_end_matches(" = ?").split([' ', '+', '×']).filter_map(|s| s.parse().ok()).collect();
        assert_eq!(v, t[0] + t[1] * t[2]);
        assert!(chyby.contains(&((t[0] + t[1]) * t[2])), "zlé poradie operácií medzi možnosťami");
    }
}
