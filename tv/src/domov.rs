//! Domovská obrazovka TV (Domov) – mozaika dlaždíc (Mozaika): rozloženie prvkov, zameranie a odozva na udalosti.
//! Rozloženie je to isté ako v návrhu (`vzhlad/examples/navrh/domov.rs`, obrázok `varianty/domov_2.png`).

use crate::navigacia::{self, Obdlznik, Smer};
use crate::udalosti::{Akcia, DruhZdroja, Kluc, UdajeDomova, Udalost};
use orchidea_vzhlad::ikony_aplikacii::Aplikacia;
use orchidea_vzhlad::miery;

/// Prvok Domova, na ktorý sa dá zamerať.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrvokDomova {
    Aplikacia(Aplikacia),
    PridatModul,
    Pocasie,
    Pokracovat(usize),
    Zdroj(DruhZdroja),
    /// Nastavenia, Stav krabičky, Aktualizácie, Vypnúť
    System(Aplikacia),
}

const W: f32 = 1920.0;
const H: f32 = 1080.0;
/// Panely Mozaiky: Aplikácie, Dnes, Počasie, Pokračovať, Zdroje, Systém (`vzhlad::miery::panely_mozaiky`).
pub fn panely() -> [Obdlznik; 6] {
    miery::panely_mozaiky().map(|(x, y, w, h)| Obdlznik::novy(x, y, w, h))
}

/// Veľkosť ikony aplikácie na Domove (body).
pub const IKONA_APLIKACIE: f32 = 128.0;

/// Ikona aplikácie č. `i` (0–7, dva rady po štyroch) v paneli Aplikácie a šírka jej bunky (pre popis).
pub fn bunka_aplikacie(i: usize) -> (Obdlznik, f32) {
    let ap = panely()[0];
    let bunka = (ap.w - 64.0) / 4.0;
    let (r, c) = (i / 4, i % 4);
    let x = ap.x + 32.0 + c as f32 * bunka + (bunka - IKONA_APLIKACIE) / 2.0;
    let y = ap.y + 92.0 + r as f32 * (IKONA_APLIKACIE + 88.0);
    (Obdlznik::novy(x, y, IKONA_APLIKACIE, IKONA_APLIKACIE), bunka)
}

/// Karty Pokračovať: veľká a dve menšie.
pub fn karty_pokracovania() -> [Obdlznik; 3] {
    let pk = panely()[3];
    let (vw, vh) = (532.0, 300.0);
    let vy = pk.y + 92.0;
    let (mw, mh) = (pk.w - 64.0 - vw - 32.0, (vh - 24.0) / 2.0);
    [
        Obdlznik::novy(pk.x + 32.0, vy, vw, vh),
        Obdlznik::novy(pk.x + 32.0 + vw + 32.0, vy, mw, mh),
        Obdlznik::novy(pk.x + 32.0 + vw + 32.0, vy + mh + 24.0, mw, mh),
    ]
}

/// Položka č. `i` (mriežka 2 × 2, ikona 44 bodov s popisom vpravo) v paneli `panel` (Zdroje, Systém).
fn polozka_v_paneli(panel: Obdlznik, i: usize) -> Obdlznik {
    let (r, c) = (i / 2, i % 2);
    Obdlznik::novy(panel.x + 32.0 + c as f32 * 292.0, panel.y + 84.0 + r as f32 * 56.0, 260.0, 44.0)
}

/// Zdroj č. `i` z `DruhZdroja::VSETKY` v paneli Zdroje.
pub fn polozka_zdroja(i: usize) -> Obdlznik {
    polozka_v_paneli(panely()[4], i)
}

/// Položky Systému: Nastavenia, Stav krabičky, Aktualizácie.
pub const POLOZKY_SYSTEMU: [Aplikacia; 3] =
    [Aplikacia::Nastavenia, Aplikacia::StavKrabicky, Aplikacia::Aktualizacie];

/// Položka Systému č. `i`.
pub fn polozka_systemu(i: usize) -> Obdlznik {
    polozka_v_paneli(panely()[5], i)
}

/// Vypnúť – samostatne vpravo hore v paneli Systém (ďaleko od Aktualizácií); obsah sa zarovná vpravo.
pub fn tlacidlo_vypnut() -> Obdlznik {
    let sy = panely()[5];
    Obdlznik::novy(sy.x + sy.w - 32.0 - 200.0, sy.y + 26.0, 200.0, 40.0)
}

/// Prvky Domova a ich polohy pre údaje `u` (bežná veľkosť písma).
pub fn rozlozenie(u: &UdajeDomova) -> Vec<(PrvokDomova, Obdlznik)> {
    let mut v = Vec::new();
    // Aplikácie: 2 rady po 4 bunkách – najviac 6 aplikácií, potom „Všetky“ a „Pridať modul“
    let mut bunky: Vec<PrvokDomova> =
        u.aplikacie.iter().take(6).map(|a| PrvokDomova::Aplikacia(*a)).collect();
    bunky.push(PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
    bunky.push(PrvokDomova::PridatModul);
    for (i, p) in bunky.into_iter().enumerate() {
        v.push((p, bunka_aplikacie(i).0));
    }
    v.push((PrvokDomova::Pocasie, panely()[2]));
    for (i, k) in karty_pokracovania().iter().enumerate().take(u.pokracovanie.len()) {
        v.push((PrvokDomova::Pokracovat(i), *k));
    }
    // Zdroje 2 × 2 (len pripojené sa dajú otvoriť – nepripojené sú tlmené a preskočia sa)
    for (i, d) in DruhZdroja::VSETKY.iter().enumerate() {
        if u.zdroje.iter().any(|(z, pripojeny)| z == d && *pripojeny) {
            v.push((PrvokDomova::Zdroj(*d), polozka_zdroja(i)));
        }
    }
    for (i, a) in POLOZKY_SYSTEMU.iter().enumerate() {
        v.push((PrvokDomova::System(*a), polozka_systemu(i)));
    }
    v.push((PrvokDomova::System(Aplikacia::Vypnut), tlacidlo_vypnut()));
    v
}

/// Stav Domova: údaje, rozloženie a zameranie.
#[derive(Debug, Clone)]
pub struct Domov {
    udaje: UdajeDomova,
    prvky: Vec<(PrvokDomova, Obdlznik)>,
    zameranie: usize,
}

/// Okraj okolo prvku, ktorý sa pri zmene zamerania prekreslí (rámik 4 + odstup 4 + zväčšenie 5 % + tieň).
const OKRAJ_PREKRESLENIA: f32 = 40.0;

impl Domov {
    /// Domov s údajmi `u`; zameranie na prvej karte Pokračovať, inak na prvej aplikácii.
    pub fn novy(u: UdajeDomova) -> Domov {
        let prvky = rozlozenie(&u);
        let mut d = Domov { udaje: u, prvky, zameranie: 0 };
        d.zameranie = d.predvolene();
        d
    }

    fn predvolene(&self) -> usize {
        self.prvky.iter().position(|(p, _)| *p == PrvokDomova::Pokracovat(0)).unwrap_or(0)
    }

    /// Bez počasia (pozadie okna prvého spustenia Počasia).
    pub(crate) fn zrus_pocasie(&mut self) {
        self.udaje.pocasie = None;
    }

    pub fn udaje(&self) -> &UdajeDomova {
        &self.udaje
    }

    /// Prvky a ich polohy (kreslenie, skúšky).
    pub fn prvky(&self) -> &[(PrvokDomova, Obdlznik)] {
        &self.prvky
    }

    /// Zameraný prvok.
    pub fn zamerany(&self) -> PrvokDomova {
        self.prvky[self.zameranie].0
    }

    fn oblast_zamerania(&self, i: usize) -> Obdlznik {
        let o = self.prvky[i].1;
        Obdlznik::novy(
            o.x - OKRAJ_PREKRESLENIA,
            o.y - OKRAJ_PREKRESLENIA,
            o.w + 2.0 * OKRAJ_PREKRESLENIA,
            o.h + 2.0 * OKRAJ_PREKRESLENIA,
        )
    }

    /// Zameria prvok `p` (napr. po návrate z aplikácie na jej ikonu); `Akcia::Nic`, ak na Domove nie je.
    pub fn zamer(&mut self, p: PrvokDomova) -> Akcia {
        match self.prvky.iter().position(|(q, _)| *q == p) {
            Some(i) => self.zamer_index(i),
            None => Akcia::Nic,
        }
    }

    fn zamer_index(&mut self, i: usize) -> Akcia {
        if i == self.zameranie {
            return Akcia::Nic;
        }
        let oblast = self.oblast_zamerania(self.zameranie).spoj(&self.oblast_zamerania(i));
        self.zameranie = i;
        Akcia::Prekresli(oblast)
    }

    /// Odozva na udalosť – čo prekresliť alebo čo má systém urobiť.
    pub fn udalost(&mut self, u: Udalost) -> Akcia {
        match u {
            Udalost::Kluc(k) => self.kluc(k),
            Udalost::Minuta(cas, datum) => {
                if cas == self.udaje.cas && datum == self.udaje.datum {
                    return Akcia::Nic;
                }
                self.udaje.cas = cas;
                self.udaje.datum = datum;
                Akcia::Prekresli(panely()[1])
            }
            Udalost::Udaje(nove) => {
                if *nove == self.udaje {
                    return Akcia::Nic;
                }
                let predtym = self.zamerany();
                self.udaje = *nove;
                self.prvky = rozlozenie(&self.udaje);
                self.zameranie =
                    self.prvky.iter().position(|(p, _)| *p == predtym).unwrap_or_else(|| self.predvolene());
                Akcia::Prekresli(Obdlznik::novy(0.0, 0.0, W, H))
            }
        }
    }

    fn kluc(&mut self, k: Kluc) -> Akcia {
        let obdlzniky: Vec<Obdlznik> = self.prvky.iter().map(|(_, o)| *o).collect();
        let smer = match k {
            Kluc::Hore => Some(Smer::Hore),
            Kluc::Dole => Some(Smer::Dole),
            Kluc::Vlavo => Some(Smer::Vlavo),
            Kluc::Vpravo => Some(Smer::Vpravo),
            _ => None,
        };
        if let Some(s) = smer {
            return match navigacia::dalsi(&obdlzniky, self.zameranie, s) {
                Some(i) => self.zamer_index(i),
                None => Akcia::Nic,
            };
        }
        match k {
            Kluc::Ok => match self.zamerany() {
                PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie) => Akcia::VsetkyAplikacie,
                PrvokDomova::Aplikacia(a) => Akcia::Spusti(a),
                PrvokDomova::PridatModul => Akcia::PridatModul,
                PrvokDomova::Pocasie => Akcia::Pocasie,
                PrvokDomova::Pokracovat(i) => Akcia::Pokracuj(i),
                PrvokDomova::Zdroj(d) => Akcia::OtvorZdroj(d),
                PrvokDomova::System(Aplikacia::Vypnut) => Akcia::Vypnut,
                PrvokDomova::System(a) => Akcia::Spusti(a),
            },
            Kluc::Domov => {
                let p = self.predvolene();
                self.zamer_index(p)
            }
            _ => Akcia::Nic,
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::udalosti::{Cas, Datum, Meniny, Pokracovanie};
    use orchidea_vzhlad::miery::{TV_OKRAJ_X, TV_OKRAJ_Y};

    fn udaje() -> UdajeDomova {
        let p = |n: &str| Pokracovanie { nazov: n.into(), postup: 0.5, zostava_s: 2400, nahlad: None };
        UdajeDomova {
            cas: Cas { hodina: 20, minuta: 45 },
            datum: Datum { rok: 2026, mesiac: 11, den: 30, den_v_tyzdni: 1 },
            meniny: vec![Meniny { krajina: "SK".into(), mena: vec!["Ondrej".into(), "Andrej".into()] }],
            pocasie: None,
            pokracovanie: vec![p("Svetlo nad jazerom"), p("Mestá v daždi"), p("Polárna noc")],
            zdroje: DruhZdroja::VSETKY.iter().map(|d| (*d, true)).collect(),
            aplikacie: vec![
                Aplikacia::Lyra,
                Aplikacia::ZivaTv,
                Aplikacia::Fotografie,
                Aplikacia::MedialnyServer,
                Aplikacia::WebovyPrehliadac,
                Aplikacia::Subory,
            ],
        }
    }

    fn index(d: &Domov, p: PrvokDomova) -> usize {
        d.prvky().iter().position(|(q, _)| *q == p).unwrap()
    }

    fn stlac(d: &mut Domov, k: Kluc) -> Akcia {
        d.udalost(Udalost::Kluc(k))
    }

    #[test]
    fn kazdy_prvok_je_dosiahnutelny_sipkami() {
        let d = Domov::novy(udaje());
        let o: Vec<Obdlznik> = d.prvky().iter().map(|(_, o)| *o).collect();
        let mut videny = vec![false; o.len()];
        let mut front = vec![d.zameranie];
        videny[d.zameranie] = true;
        while let Some(i) = front.pop() {
            for s in [Smer::Hore, Smer::Dole, Smer::Vlavo, Smer::Vpravo] {
                if let Some(j) = navigacia::dalsi(&o, i, s)
                    && !videny[j]
                {
                    videny[j] = true;
                    front.push(j);
                }
            }
        }
        let nedosiahnute: Vec<_> =
            d.prvky().iter().zip(&videny).filter(|(_, v)| !**v).map(|(p, _)| p.0).collect();
        assert!(nedosiahnute.is_empty(), "nedosiahnuteľné: {nedosiahnute:?}");
    }

    #[test]
    fn pohyb_zamerania_podla_rozlozenia() {
        let mut d = Domov::novy(udaje());
        assert_eq!(d.zamerany(), PrvokDomova::Pokracovat(0));
        // z veľkej karty hore do Aplikácií, potom doprava v rade
        stlac(&mut d, Kluc::Hore);
        assert!(matches!(d.zamerany(), PrvokDomova::Aplikacia(_) | PrvokDomova::PridatModul));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::ZivaTv));
        stlac(&mut d, Kluc::Dole);
        assert_eq!(d.zamerany(), PrvokDomova::Aplikacia(Aplikacia::Subory));
        // z poslednej aplikácie v rade doprava na Počasie (pravý stĺpec)
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::MedialnyServer));
        stlac(&mut d, Kluc::Vpravo);
        assert_eq!(d.zamerany(), PrvokDomova::Pocasie);
        // Vypnúť nie je susedom Aktualizácií (kritika A) – z Aktualizácií doprava ide na Stav krabičky alebo nič
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Aktualizacie));
        stlac(&mut d, Kluc::Vpravo);
        assert_ne!(d.zamerany(), PrvokDomova::System(Aplikacia::Vypnut));
    }

    #[test]
    fn ok_vrati_akciu_a_domov_vrati_zameranie() {
        let mut d = Domov::novy(udaje());
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pokracuj(0));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::Lyra));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Spusti(Aplikacia::Lyra));
        d.zameranie = index(&d, PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::VsetkyAplikacie);
        d.zameranie = index(&d, PrvokDomova::System(Aplikacia::Vypnut));
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Vypnut);
        d.zameranie = index(&d, PrvokDomova::Pocasie);
        assert_eq!(stlac(&mut d, Kluc::Ok), Akcia::Pocasie);
        assert!(matches!(stlac(&mut d, Kluc::Domov), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), PrvokDomova::Pokracovat(0));
        assert_eq!(stlac(&mut d, Kluc::Domov), Akcia::Nic);
        assert_eq!(stlac(&mut d, Kluc::Spat), Akcia::Nic);
    }

    #[test]
    fn chladny_system_prekresli_len_co_sa_zmenilo() {
        let mut d = Domov::novy(udaje());
        let (c, dt) = (d.udaje().cas, d.udaje().datum);
        assert_eq!(d.udalost(Udalost::Minuta(c, dt)), Akcia::Nic);
        assert_eq!(
            d.udalost(Udalost::Minuta(Cas { hodina: 20, minuta: 46 }, dt)),
            Akcia::Prekresli(panely()[1])
        );
        // pohyb zamerania prekreslí len okolie starého a nového prvku (z veľkej karty na malú ≈ 20 % plochy)
        match stlac(&mut d, Kluc::Vpravo) {
            Akcia::Prekresli(o) => assert!(o.w * o.h < 0.25 * W * H, "{o:?}"),
            a => panic!("{a:?}"),
        }
        // rovnaké údaje = nič; zmena = celá obrazovka a zameranie ostane na tom istom prvku
        let u = d.udaje().clone();
        let z = d.zamerany();
        assert_eq!(d.udalost(Udalost::Udaje(Box::new(u.clone()))), Akcia::Nic);
        let mut u2 = u;
        u2.zdroje[0].1 = false;
        assert!(matches!(d.udalost(Udalost::Udaje(Box::new(u2))), Akcia::Prekresli(_)));
        assert_eq!(d.zamerany(), z);
    }

    #[test]
    fn nepripojeny_zdroj_a_menej_aplikacii() {
        let mut u = udaje();
        u.zdroje[1].1 = false;
        u.aplikacie.truncate(2);
        let d = Domov::novy(u);
        assert!(!d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Zdroj(DruhZdroja::Karta)));
        assert!(d.prvky().iter().any(|(p, _)| *p == PrvokDomova::Aplikacia(Aplikacia::VsetkyAplikacie)));
        // prvky sú v panely a v bezpečnej ploche
        for (p, o) in d.prvky() {
            assert!(o.x >= TV_OKRAJ_X && o.x + o.w <= W - TV_OKRAJ_X, "{p:?} {o:?}");
            assert!(o.y >= TV_OKRAJ_Y && o.y + o.h <= H - TV_OKRAJ_Y, "{p:?} {o:?}");
        }
    }
}
