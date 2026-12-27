//! **TV jedálniček** – odporúčanie na celý deň alebo týždeň naprieč stanicami. Deň má chody ako jedlo (raňajky,
//! desiata, obed, olovrant, večera, hlavný chod, dezert); na každý chod sa vyberie jedna relácia tak, aby sa nič
//! neprekrývalo, nič sa neopakovalo a deň nebol jednotvárny. Hľadá sa lúčom (beam search) šírky 40 cez chody dňa;
//! body kandidáta skladá kvalita (hodnotenie), chuť chodu k téme, primeraná dĺžka a tresty za opakovanie titulu,
//! témy včerajšieho chodu a nevhodný čas. Overujú vzory `jedalnicek.json` a `velky-vysledky.json`.

use std::collections::{HashMap, HashSet};

use crate::cas::Pasmo;
use crate::filter::kluc_titulu;
use crate::model::{Druh, Relacia};
use crate::temy::{Tema, temy_relacie};

/// Chod dňa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chod {
    Ranajky,
    Dopoludnie,
    Obed,
    Popoludnie,
    Vecera,
    Hlavny,
    Dezert,
}

/// Predpis chodu: okno začiatku (minúty od polnoci), primeraná dĺžka (minúty) a chute k témam.
#[derive(Debug, Clone, Copy)]
pub struct Predpis {
    pub chod: Chod,
    pub id: &'static str,
    pub nazov: &'static str,
    pub od: i64,
    pub do_: i64,
    pub dlzka: (f64, f64),
    pub chute: &'static [(Tema, f64)],
    /// večerný chod: nevhodné sú relácie pre deti
    pub vecerny: bool,
}

/// Chody v poradí dňa.
pub const CHODY: [Predpis; 7] = [
    Predpis {
        chod: Chod::Ranajky,
        id: "ranajky",
        nazov: "Raňajky",
        od: 360,
        do_: 540,
        dlzka: (10.0, 125.0),
        chute: &[(Tema::Spravy, 0.25), (Tema::Zabava, 0.25), (Tema::Deti, 0.1), (Tema::Dokument, 0.1)],
        vecerny: false,
    },
    Predpis {
        chod: Chod::Dopoludnie,
        id: "dopoludnie",
        nazov: "Desiata",
        od: 540,
        do_: 710,
        dlzka: (20.0, 120.0),
        chute: &[(Tema::Dokument, 0.2), (Tema::Serial, 0.1), (Tema::Deti, 0.1), (Tema::Umenie, 0.1)],
        vecerny: false,
    },
    Predpis {
        chod: Chod::Obed,
        id: "obed",
        nazov: "Obed",
        od: 710,
        do_: 850,
        dlzka: (20.0, 100.0),
        chute: &[
            (Tema::Spravy, 0.1),
            (Tema::Dokument, 0.15),
            (Tema::Komedia, 0.1),
            (Tema::Serial, 0.1),
            (Tema::Zabava, 0.1),
        ],
        vecerny: false,
    },
    Predpis {
        chod: Chod::Popoludnie,
        id: "popoludnie",
        nazov: "Olovrant",
        od: 850,
        do_: 1060,
        dlzka: (40.0, 200.0),
        chute: &[
            (Tema::Film, 0.15),
            (Tema::Rozpravka, 0.25),
            (Tema::Dokument, 0.1),
            (Tema::Sport, 0.1),
            (Tema::Komedia, 0.1),
        ],
        vecerny: false,
    },
    Predpis {
        chod: Chod::Vecera,
        id: "vecera",
        nazov: "Večera",
        od: 1060,
        do_: 1190,
        dlzka: (15.0, 80.0),
        chute: &[(Tema::Spravy, 0.45), (Tema::Dokument, 0.1), (Tema::Komedia, 0.1), (Tema::Rozpravka, 0.05)],
        vecerny: false,
    },
    Predpis {
        chod: Chod::Hlavny,
        id: "hlavny",
        nazov: "Hlavný chod",
        od: 1190,
        do_: 1310,
        dlzka: (75.0, 240.0),
        chute: &[(Tema::Film, 0.3), (Tema::Komedia, 0.25), (Tema::Krimi, 0.2), (Tema::Biografia, 0.25)],
        vecerny: true,
    },
    Predpis {
        chod: Chod::Dezert,
        id: "dezert",
        nazov: "Dezert",
        od: 1310,
        do_: 1470,
        dlzka: (20.0, 150.0),
        chute: &[(Tema::Umenie, 0.25), (Tema::Komedia, 0.15), (Tema::Krimi, 0.1), (Tema::Serial, 0.1)],
        vecerny: true,
    },
];

impl Chod {
    /// Predpis chodu.
    pub fn predpis(self) -> &'static Predpis {
        CHODY.iter().find(|p| p.chod == self).expect("každý chod má predpis")
    }

    pub fn id(self) -> &'static str {
        self.predpis().id
    }

    pub fn z_id(id: &str) -> Option<Chod> {
        CHODY.iter().find(|p| p.id == id).map(|p| p.chod)
    }
}

/// Vlastný dôvod výberu relácie (napr. „je v tvojom zozname“).
pub type Dovod = dyn Fn(&Relacia) -> Option<String>;

/// Zadanie jedálnička.
pub struct ZadanieJedalnicka<'a> {
    /// polnoci dní, na ktoré sa skladá
    pub dni: Vec<i64>,
    pub chody: Vec<Chod>,
    pub teraz: i64,
    /// úprava podľa človeka: kladná je chuť, záporná nechuť (približne −1 až 1)
    pub bonus: Option<&'a dyn Fn(&Relacia) -> f64>,
    /// dôvod, ktorý má prednosť pred všeobecným („je v tvojom zozname“)
    pub dovod: Option<&'a Dovod>,
    pub pripnute: HashSet<String>,
    pub vynechane: HashSet<String>,
    /// stanice zamerané na umenie
    pub umelecke: HashSet<String>,
    pub pasmo: Pasmo,
}

impl std::fmt::Debug for ZadanieJedalnicka<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ZadanieJedalnicka")
            .field("dni", &self.dni)
            .field("chody", &self.chody)
            .finish_non_exhaustive()
    }
}

impl ZadanieJedalnicka<'_> {
    /// Zadanie bez úprav podľa človeka.
    pub fn nove(dni: Vec<i64>, chody: Vec<Chod>, teraz: i64) -> ZadanieJedalnicka<'static> {
        ZadanieJedalnicka {
            dni,
            chody,
            teraz,
            bonus: None,
            dovod: None,
            pripnute: HashSet::new(),
            vynechane: HashSet::new(),
            umelecke: HashSet::new(),
            pasmo: Pasmo::default(),
        }
    }
}

/// Jedlo – výber na jeden chod.
#[derive(Debug, Clone, PartialEq)]
pub struct Jedlo {
    pub chod: Chod,
    pub relacia: Option<Relacia>,
    /// ako dobre relácia sadla do chodu (na porovnanie a vysvetlenie)
    pub body: f64,
    /// prečo práve táto (veta na obrazovku)
    pub preco: String,
    /// najviac dve náhrady
    pub ine: Vec<Relacia>,
}

const MIN: i64 = 60;
const VYRAZNE: [Tema; 12] = [
    Tema::Krimi,
    Tema::Komedia,
    Tema::Biografia,
    Tema::Rozpravka,
    Tema::Umenie,
    Tema::Dokument,
    Tema::Deti,
    Tema::Film,
    Tema::Serial,
    Tema::Sport,
    Tema::Spravy,
    Tema::Zabava,
];
const NAJMENEJ: f64 = 0.25;
const NAJ_KANDIDATOV: usize = 24;
const SIRKA_HLADANIA: usize = 40;

#[derive(Debug, Clone)]
struct Kandidat<'r> {
    r: &'r Relacia,
    body: f64,
    tema: Tema,
    kluc: String,
    pevny: bool,
}

#[derive(Debug, Clone)]
struct Cesta {
    body: f64,
    koniec: i64,
    vyber: Vec<Option<usize>>,
}

fn kvalita(r: &Relacia) -> f64 {
    r.hodnotenie.map_or(0.3, |h| ((h - 5.0) / 4.0).clamp(0.0, 1.1))
}

fn kandidati<'r>(
    relacie: &[&'r Relacia],
    polnoc: i64,
    c: &Predpis,
    z: &ZadanieJedalnicka,
    uz_bolo: &HashSet<String>,
) -> Vec<Kandidat<'r>> {
    let mut v = Vec::new();
    let zaciatok = z.pasmo.cas_dna(polnoc, c.od);
    let koniec = z.pasmo.cas_dna(polnoc, c.do_);
    for &r in relacie {
        let dlzka = r.minuty();
        if r.od < zaciatok || r.od >= koniec || dlzka < 5.0 || r.do_ <= z.teraz {
            continue;
        }
        let pevny = z.pripnute.contains(&r.id);
        if !pevny && (z.vynechane.contains(&r.id) || r.od < z.teraz - 10 * MIN) {
            continue;
        }
        let kluc = kluc_titulu(r);
        let temy = temy_relacie(r, z.umelecke.contains(&r.stanica));
        let tema = *VYRAZNE.iter().find(|t| temy.contains(t)).expect("relácia má aspoň jednu tému");
        // správy a počasie sa opakujú každý deň, pri ostatnom je opakovanie na závadu
        let opakovane = if uz_bolo.contains(&kluc) && r.druh != Druh::Spravy { 0.7 } else { 0.0 };
        // desivé cez deň a pre najmenších neskoro večer nepatrí
        let nevhodne = if c.vecerny {
            if r.druh == Druh::Deti { 0.7 } else { 0.0 }
        } else if r.ma_zaner("horor") || r.ma_zaner("triler") {
            0.6
        } else if r.ma_zaner("krimi") && c.od < 700 {
            0.2
        } else {
            0.0
        };
        let chut = temy
            .iter()
            .map(|t| c.chute.iter().find(|x| x.0 == *t).map_or(0.0, |x| x.1))
            .fold(0.0f64, f64::max);
        let mimo = if dlzka < c.dlzka.0 || dlzka > c.dlzka.1 { 0.35 } else { 0.0 };
        let body = kvalita(r) + chut - mimo - opakovane - nevhodne
            + if r.premiera { 0.08 } else { 0.0 }
            + z.bonus.map_or(0.0, |b| b(r))
            + if pevny { 100.0 } else { 0.0 };
        // radšej voľný chod než vybrať niečo iba preto, aby tam niečo bolo
        if body >= NAJMENEJ {
            v.push(Kandidat { r, body, tema, kluc, pevny });
        }
    }
    v.sort_by(|a, b| b.body.total_cmp(&a.body).then(a.r.od.cmp(&b.r.od)));
    v.truncate(NAJ_KANDIDATOV);
    v
}

/// Desatinné číslo s čiarkou a jedným miestom („8,4“).
fn desatinne(n: f64) -> String {
    format!("{:.1}", n).replace('.', ",")
}

fn vysvetli(k: &Kandidat, ostatni: &[Kandidat], z: &ZadanieJedalnicka) -> String {
    if let Some(d) = z.dovod.and_then(|f| f(k.r)) {
        return d;
    }
    if k.pevny {
        return "Pripol si to.".into();
    }
    if let Some(h) = k.r.hodnotenie {
        if !ostatni.iter().any(|o| o.r.hodnotenie.unwrap_or(0.0) > h) && h >= 7.0 {
            return format!("Najlepšie hodnotené v tomto čase ({}).", desatinne(h));
        }
        if h >= 7.5 {
            return format!("Vysoko hodnotené ({}) a časom sem zapadá.", desatinne(h));
        }
        return format!("Zapadá časom, hodnotenie {}.", desatinne(h));
    }
    if k.r.druh == Druh::Spravy {
        return "Prehľad dňa v čase, keď ho býva treba.".into();
    }
    if k.r.premiera {
        return "Premiéra; hodnotenie ešte nepoznáme.".into();
    }
    "Vybrané podľa času a druhu, hodnotenie nepoznáme.".into()
}

/// Jedálniček pre každý deň; chod bez vhodnej relácie ostane prázdny.
pub fn zloz_jedalnicek(relacie: &[Relacia], z: &ZadanieJedalnicka) -> Vec<Vec<Jedlo>> {
    let predpisy: Vec<&Predpis> = CHODY.iter().filter(|c| z.chody.contains(&c.chod)).collect();
    let mut uz_bolo: HashSet<String> = HashSet::new();
    let mut vcera: HashMap<Chod, Tema> = HashMap::new();
    let mut vysledok = Vec::new();
    for &polnoc in &z.dni {
        // iba hrubý výber, chody majú vlastné časy
        let okolo: Vec<&Relacia> =
            relacie.iter().filter(|r| r.od >= polnoc && r.od < polnoc + 1600 * MIN).collect();
        let ponuka: Vec<Vec<Kandidat>> =
            predpisy.iter().map(|c| kandidati(&okolo, polnoc, c, z, &uz_bolo)).collect();
        let mut cesty = vec![Cesta { body: 0.0, koniec: 0, vyber: Vec::new() }];
        for (i, c) in predpisy.iter().enumerate() {
            let mut dalsie: Vec<Cesta> = Vec::new();
            for s in &cesty {
                let mut prazdna = s.clone();
                prazdna.vyber.push(None);
                dalsie.push(prazdna);
                for (ki, k) in ponuka[i].iter().enumerate() {
                    if k.r.od < s.koniec - 2 * MIN {
                        continue;
                    }
                    let mut trest = if vcera.get(&c.chod) == Some(&k.tema) && k.tema != Tema::Spravy {
                        0.15
                    } else {
                        0.0
                    };
                    let mut opakuje = false;
                    for (j, x) in s.vyber.iter().enumerate() {
                        let Some(x) = x.map(|xi| &ponuka[j][xi]) else { continue };
                        if x.kluc == k.kluc {
                            opakuje = true;
                        }
                        if x.tema == k.tema {
                            trest += 0.18;
                        }
                    }
                    if opakuje && !k.pevny {
                        continue;
                    }
                    let mut vyber = s.vyber.clone();
                    vyber.push(Some(ki));
                    dalsie.push(Cesta { body: s.body + k.body - trest, koniec: k.r.do_, vyber });
                }
            }
            dalsie.sort_by(|a, b| b.body.total_cmp(&a.body));
            dalsie.truncate(SIRKA_HLADANIA);
            cesty = dalsie;
        }
        let vyber: Vec<Option<&Kandidat>> =
            cesty[0].vyber.iter().enumerate().map(|(j, x)| x.map(|xi| &ponuka[j][xi])).collect();
        vcera = HashMap::new();
        let pouzite: HashSet<&str> = vyber.iter().flatten().map(|k| k.kluc.as_str()).collect();
        let mut den = Vec::new();
        for (i, c) in predpisy.iter().enumerate() {
            let k = vyber[i];
            if let Some(k) = k {
                vcera.insert(c.chod, k.tema);
                uz_bolo.insert(k.kluc.clone());
            }
            let predtym = vyber[..i].iter().rev().flatten().next().map_or(0, |x| x.r.do_);
            let potom = vyber[i + 1..].iter().flatten().next().map_or(i64::MAX, |x| x.r.od);
            let mut ine: Vec<Relacia> = Vec::new();
            for o in &ponuka[i] {
                if pouzite.contains(o.kluc.as_str())
                    || o.r.od < predtym - 2 * MIN
                    || o.r.do_ > potom.saturating_add(2 * MIN)
                    || ine.iter().any(|x| kluc_titulu(x) == o.kluc)
                {
                    continue;
                }
                ine.push(o.r.clone());
                if ine.len() == 2 {
                    break;
                }
            }
            den.push(Jedlo {
                chod: c.chod,
                relacia: k.map(|k| k.r.clone()),
                body: k.map_or(0.0, |k| k.body),
                preco: k
                    .map_or_else(|| "Nič výnimočné, dopraj si voľno.".into(), |k| vysvetli(k, &ponuka[i], z)),
                ine,
            });
        }
        vysledok.push(den);
    }
    vysledok
}
