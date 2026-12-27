//! **Skladač večera** – z relácií v zadanom čase vyberie postupnosť, ktorá sa neprekrýva a má najväčší úžitok.
//! Je to vážené rozvrhovanie úsekov (weighted interval scheduling) riešené dynamickým programovaním: relácie sa
//! spracúvajú podľa začiatku, nadväzuje sa na tie, čo už skončili, a pre každú stanicu a druh stačí pamätať si
//! najlepší koniec – práca rastie s počtom relácií, nie s jeho druhou mocninou. Cena za prepnutie stanice, za
//! nevyužitý čas a (pri pestrom večere) za opakovanie druhu robí z výsledku večer, nie zoznam najlepších relácií.
//! Ten istý titul večer dvakrát nechceme: zo zhodných ostane najužitočnejší. Overujú vzory `vecer.json` a
//! `velky-vysledky.json` (večer a 255 skladieb staníc s úžitkom na 4 desatinné miesta).

use std::collections::{HashMap, HashSet};

use crate::filter::{kluc_casti, kluc_titulu};
use crate::model::{Druh, Relacia};

/// Povaha večera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Povaha {
    /// najlepšie relácie, prepínanie málo vadí
    Najlepsi,
    /// čo najmenej prepínania
    Pokojny,
    /// rôzne druhy za sebou
    Pestry,
}

impl Povaha {
    pub fn id(self) -> &'static str {
        match self {
            Povaha::Najlepsi => "najlepsi",
            Povaha::Pokojny => "pokojny",
            Povaha::Pestry => "pestry",
        }
    }

    pub fn z_id(id: &str) -> Option<Povaha> {
        [Povaha::Najlepsi, Povaha::Pokojny, Povaha::Pestry].into_iter().find(|p| p.id() == id)
    }

    /// (prepnutie stanice, cena minúty medzery, opakovanie druhu)
    fn cena(self) -> (f64, f64, f64) {
        match self {
            Povaha::Najlepsi => (6.0, 0.35, 0.0),
            Povaha::Pokojny => (45.0, 0.6, 0.0),
            Povaha::Pestry => (3.0, 0.35, 60.0),
        }
    }
}

/// Zadanie večera.
pub struct Zadanie<'a> {
    pub od: i64,
    pub do_: i64,
    pub povaha: Povaha,
    /// relácie, ktoré tam musia byť (identifikátory)
    pub pripnute: HashSet<String>,
    /// relácie, ktoré tam nesmú byť
    pub vynechane: HashSet<String>,
    /// úprava úžitku podľa človeka, napríklad menej za už videné
    pub bonus: Option<&'a dyn Fn(&Relacia) -> f64>,
}

impl std::fmt::Debug for Zadanie<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Zadanie")
            .field("od", &self.od)
            .field("do_", &self.do_)
            .field("povaha", &self.povaha)
            .field("pripnute", &self.pripnute)
            .field("vynechane", &self.vynechane)
            .field("bonus", &self.bonus.is_some())
            .finish()
    }
}

impl Zadanie<'_> {
    /// Zadanie bez pripnutých, vynechaných a bonusu.
    pub fn nove(od: i64, do_: i64, povaha: Povaha) -> Zadanie<'static> {
        Zadanie { od, do_, povaha, pripnute: HashSet::new(), vynechane: HashSet::new(), bonus: None }
    }
}

/// Zložený večer.
#[derive(Debug, Clone, PartialEq)]
pub struct Vecer {
    pub relacie: Vec<Relacia>,
    /// celkový úžitok (pripnutá relácia pridáva 1 000 000)
    pub uzitok: f64,
    /// nevyužité minúty
    pub volne: i64,
}

/// Úžitok relácie: minúty × kvalita^1,6 (kvalita z hodnotenia, bez hodnotenia 0,35).
pub fn uzitok(r: &Relacia) -> f64 {
    let kvalita = r.hodnotenie.map_or(0.35, |h| ((h - 5.0) / 4.0).max(0.05));
    r.minuty() * kvalita.powf(1.6)
}

/// Zloží večer; ten istý titul (alebo časť seriálu) sa neopakuje, správy môžu.
pub fn zloz_vecer(relacie: &[Relacia], z: &Zadanie) -> Vecer {
    let mut vynechane = z.vynechane.clone();
    loop {
        let v = zloz_raz(relacie, z, &vynechane);
        let mut mam: HashMap<String, &Relacia> = HashMap::new();
        let mut opakuje = false;
        for r in &v.relacie {
            if r.druh == Druh::Spravy {
                continue;
            }
            let k = kluc_casti(r).unwrap_or_else(|| kluc_titulu(r));
            let Some(prvy) = mam.get(&k) else {
                mam.insert(k, r);
                continue;
            };
            let zbytocny = if z.pripnute.contains(&r.id) { *prvy } else { r };
            if z.pripnute.contains(&zbytocny.id) {
                continue;
            }
            vynechane.insert(zbytocny.id.clone());
            opakuje = true;
        }
        if !opakuje {
            return v;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Koniec {
    hodnota: f64,
    kto: usize,
}

/// Mapa v poradí vloženia (pri zhode rozhoduje skoršie vloženie).
fn lepsi(m: &mut Vec<(Druh, Koniec)>, druh: Druh, n: Koniec) {
    match m.iter_mut().find(|x| x.0 == druh) {
        Some(x) if n.hodnota > x.1.hodnota => x.1 = n,
        Some(_) => {}
        None => m.push((druh, n)),
    }
}

fn zloz_raz(relacie: &[Relacia], z: &Zadanie, vynechane: &HashSet<String>) -> Vecer {
    const MIN: f64 = 60.0;
    let (prepnutie, medzera, opakovanie) = z.povaha.cena();
    let pripnute: Vec<&Relacia> = relacie.iter().filter(|r| z.pripnute.contains(&r.id)).collect();
    let prekryva = |a: &Relacia, b: &Relacia| a.od < b.do_ && b.od < a.do_;
    let mut k: Vec<&Relacia> = relacie
        .iter()
        .filter(|r| {
            z.pripnute.contains(&r.id)
                || (r.od >= z.od
                    && r.do_ <= z.do_
                    && r.do_ - r.od >= 5 * 60
                    && !vynechane.contains(&r.id)
                    && !pripnute.iter().any(|p| prekryva(p, r)))
        })
        .collect();
    k.sort_by(|a, b| a.od.cmp(&b.od).then(a.do_.cmp(&b.do_)));
    let mut podla_konca: Vec<usize> = (0..k.len()).collect();
    podla_konca.sort_by_key(|&i| k[i].do_);

    let mut podla_druhu: Vec<(Druh, Koniec)> = Vec::new();
    let mut podla_stanice: Vec<(&str, Vec<(Druh, Koniec)>)> = Vec::new();
    let mut najlepsie: Vec<f64> = Vec::with_capacity(k.len());
    let mut predtym: Vec<Option<usize>> = Vec::with_capacity(k.len());
    let mut uz = 0;
    for r in &k {
        while uz < k.len() && k[podla_konca[uz]].do_ <= r.od {
            let j = podla_konca[uz];
            let n = Koniec { hodnota: najlepsie[j] + (k[j].do_ as f64 / MIN) * medzera, kto: j };
            lepsi(&mut podla_druhu, k[j].druh, n);
            let st = k[j].stanica.as_str();
            match podla_stanice.iter_mut().find(|x| x.0 == st) {
                Some(m) => lepsi(&mut m.1, k[j].druh, n),
                None => podla_stanice.push((st, vec![(k[j].druh, n)])),
            }
            uz += 1;
        }
        let mut max = -(((r.od - z.od) as f64 / MIN).max(0.0)) * medzera;
        let mut kto = None;
        let mut skus = |m: &[(Druh, Koniec)], prep: f64| {
            for (druh, x) in m {
                let v = x.hodnota
                    - (r.od as f64 / MIN) * medzera
                    - prep
                    - if *druh == r.druh { opakovanie } else { 0.0 };
                if v > max {
                    max = v;
                    kto = Some(x.kto);
                }
            }
        };
        if let Some(m) = podla_stanice.iter().find(|x| x.0 == r.stanica) {
            skus(&m.1, 0.0);
        }
        skus(&podla_druhu, prepnutie);
        let bonus = z.bonus.map_or(0.0, |b| b(r));
        najlepsie.push(max + uzitok(r) + bonus + if z.pripnute.contains(&r.id) { 1e6 } else { 0.0 });
        predtym.push(kto);
    }

    let mut i = None;
    let mut spolu = f64::NEG_INFINITY;
    for (j, v) in najlepsie.iter().enumerate() {
        let s = v - (((z.do_ - k[j].do_) as f64 / MIN).max(0.0)) * medzera;
        if s > spolu {
            spolu = s;
            i = Some(j);
        }
    }
    let mut cesta: Vec<Relacia> = Vec::new();
    while let Some(j) = i {
        cesta.push(k[j].clone());
        i = predtym[j];
    }
    cesta.reverse();
    let obsadene: i64 = cesta.iter().map(|r| r.do_.min(z.do_) - r.od.max(z.od)).sum();
    let volne = ((z.do_ - z.od - obsadene) as f64 / MIN + 0.5).floor().max(0.0) as i64;
    Vecer { relacie: cesta, uzitok: spolu, volne }
}
