// SPDX-License-Identifier: Apache-2.0
//! **Čo si počítač o aktualizáciách pamätá** – `zaznam.txt`, riadky `kľúč=hodnota` a kontrolný odtlačok. Zapisuje sa
//! cez premenovanie, výpadok nechá starý celý. Poškodený alebo chýbajúci záznam program nezastaví: platí predvolený
//! a staršiu verziu aj tak neprijme, lebo porovnáva s vlastným časom zostavenia. Riadky, ktoré verzia nepozná, preskočí.

use crate::sklad::zapis;
use orchidea_jadro::odtlacok::Odtlacok;
use std::io;
use std::path::Path;

pub const SUBOR: &str = "zaznam.txt";
/// Po toľkých nevydarených pokusoch si verzia dá na [`ODKLAD`] pokoj; toľko je aj spustení novej verzie bez potvrdenia.
pub const POKUSOV: u32 = 3;
/// Koľko sekúnd sa verzia, ktorú sa nedarí nainštalovať, sama neskúša. Príčina býva v počítači a pominie.
pub const ODKLAD: u64 = 3 * 24 * 3600;
/// Najviac zlyhaných verzií v zázname (najstaršie vypadnú – novšiu verziu aj tak stráži najvyšší čas).
const ZLYHANYCH: usize = 32;

/// Rozrobený krok.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Faza {
    #[default]
    Ziadna,
    /// stiahnuté a overené, čaká na inštaláciu
    Pripravene,
    /// beží inštalátor
    Instaluje,
    /// nainštalovaná verzia sa skúša
    Skusa,
    /// skúška bez okna prešla, čaká sa na prvé skutočné spustenie
    PrveSpustenie,
}

const FAZY: [(&str, Faza); 5] = [
    ("ziadna", Faza::Ziadna),
    ("pripravene", Faza::Pripravene),
    ("instaluje", Faza::Instaluje),
    ("skusa", Faza::Skusa),
    ("prve-spustenie", Faza::PrveSpustenie),
];

/// Ako sa skončila posledná aktualizácia; stránka to človeku raz ukáže.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vysledok {
    Aktualizovane,
    /// nová verzia nenabehla, vrátila sa predošlá
    Vratene,
    /// predošlú verziu si vrátil človek
    VrateneClovekom,
    /// predošlá verzia sa nedala vrátiť na miesto (súbor niečo držalo)
    Nevratene,
    /// inštalátor nič nezmenil
    Nepodarilo,
    /// kópia programu sa nedala spustiť alebo zmizla (antivírus)
    Zablokovane,
}

const VYSLEDKY: [(&str, Vysledok); 6] = [
    ("aktualizovane", Vysledok::Aktualizovane),
    ("vratene", Vysledok::Vratene),
    ("vratene-clovekom", Vysledok::VrateneClovekom),
    ("nevratene", Vysledok::Nevratene),
    ("nepodarilo", Vysledok::Nepodarilo),
    ("zablokovane", Vysledok::Zablokovane),
];

impl Vysledok {
    pub fn slovo(self) -> &'static str {
        VYSLEDKY.iter().find(|v| v.1 == self).map_or("", |v| v.0)
    }
}

/// Predošlá verzia v súbore [`crate::KOPIA`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Predosla {
    pub cas: u64,
    pub blake3: Odtlacok,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zaznam {
    pub zapnute: bool,
    /// brať skúšobné vydania
    pub skuska: bool,
    /// posledná vydarená kontrola (sekundy od 1970)
    pub kontrola: u64,
    /// najvyšší čas zostavenia z platne podpísaného stabilného a skúšobného vydania; nikdy neklesne
    pub najvyssi: u64,
    pub najvyssi_skuska: u64,
    /// odkedy nová verzia čaká na stiahnutie; 0 = nečaká
    pub caka_od: u64,
    /// verzia, ktorú sa nepodarilo nainštalovať, a dokedy sa sama neskúša
    pub odklad: Option<(u64, u64)>,
    /// časy verzií, ktoré tu nenabehli alebo ich človek vrátil
    pub zlyhane: Vec<u64>,
    pub faza: Faza,
    /// čas verzie, ktorej sa fáza a pokusy týkajú
    pub ciel: u64,
    pub pokusy: u32,
    /// koľkokrát sa nová verzia spustila a ešte nepotvrdila, že žije
    pub starty: u32,
    pub predosla: Option<Predosla>,
    pub vysledok: Option<Vysledok>,
}

impl Default for Zaznam {
    fn default() -> Self {
        Zaznam {
            zapnute: true,
            skuska: false,
            kontrola: 0,
            najvyssi: 0,
            najvyssi_skuska: 0,
            caka_od: 0,
            odklad: None,
            zlyhane: Vec::new(),
            faza: Faza::Ziadna,
            ciel: 0,
            pokusy: 0,
            starty: 0,
            predosla: None,
            vysledok: None,
        }
    }
}

impl Zaznam {
    pub fn do_textu(&self) -> String {
        let ano = |b: bool| if b { "ano" } else { "nie" };
        let zlyhane: Vec<String> = self.zlyhane.iter().map(u64::to_string).collect();
        let faza = FAZY.iter().find(|f| f.1 == self.faza).map_or("", |f| f.0);
        let mut t = format!(
            "zapnute={}\nskusobne={}\nkontrola_cas={}\nnajvyssi={}\nnajvyssi_skuska={}\ncaka_od={}\nzlyhane={}\nfaza={faza}\nciel={}\npokusy={}\nstarty={}\n",
            ano(self.zapnute),
            ano(self.skuska),
            self.kontrola,
            self.najvyssi,
            self.najvyssi_skuska,
            self.caka_od,
            zlyhane.join(" "),
            self.ciel,
            self.pokusy,
            self.starty
        );
        if let Some(p) = &self.predosla {
            t += &format!("predosla={} {}\n", p.cas, p.blake3.sestnastkovo());
        }
        if let Some((c, d)) = self.odklad {
            t += &format!("odklad={c} {d}\n");
        }
        if let Some(v) = self.vysledok {
            t += &format!("vysledok={}\n", v.slovo());
        }
        let k = Odtlacok::z(t.as_bytes()).sestnastkovo();
        t + "odtlacok=" + &k + "\n"
    }

    /// `None` = poškodený alebo neúplný.
    pub fn z_textu(t: &str) -> Option<Zaznam> {
        let (telo, k) = t.strip_suffix('\n')?.rsplit_once("odtlacok=")?;
        if Odtlacok::z(telo.as_bytes()).sestnastkovo() != k {
            return None;
        }
        let pole = |k: &str| telo.lines().find_map(|r| r.strip_prefix(k)?.strip_prefix('='));
        let cislo = |k: &str| pole(k).and_then(|h| h.parse::<u64>().ok()).unwrap_or(0);
        let male = |k: &str| u32::try_from(cislo(k)).unwrap_or(u32::MAX);
        let predosla = pole("predosla").and_then(|h| {
            let (cas, o) = h.split_once(' ')?;
            Some(Predosla { cas: cas.parse().ok()?, blake3: Odtlacok::zo_sestnastkovej(o)? })
        });
        Some(Zaznam {
            zapnute: pole("zapnute") != Some("nie"),
            skuska: pole("skusobne") == Some("ano"),
            kontrola: cislo("kontrola_cas"),
            najvyssi: cislo("najvyssi"),
            najvyssi_skuska: cislo("najvyssi_skuska"),
            caka_od: cislo("caka_od"),
            odklad: pole("odklad").and_then(|h| {
                let (c, d) = h.split_once(' ')?;
                Some((c.parse().ok()?, d.parse().ok()?))
            }),
            zlyhane: pole("zlyhane")?.split(' ').filter_map(|c| c.parse().ok()).collect(),
            faza: FAZY.iter().find(|f| Some(f.0) == pole("faza")).map_or(Faza::Ziadna, |f| f.1),
            ciel: cislo("ciel"),
            pokusy: male("pokusy"),
            starty: male("starty"),
            predosla,
            vysledok: VYSLEDKY.iter().find(|v| Some(v.0) == pole("vysledok")).map(|v| v.1),
        })
    }

    pub fn nacitaj(koren: &Path) -> Zaznam {
        std::fs::read_to_string(koren.join(SUBOR)).ok().and_then(|t| Zaznam::z_textu(&t)).unwrap_or_default()
    }

    pub fn uloz(&self, koren: &Path) -> io::Result<()> {
        zapis(&koren.join(SUBOR), self.do_textu().as_bytes())
    }

    /// Najvyšší prijatý čas pre kanál, ktorý si človek zvolil. Kto sa zo skúšobných verzií vráti k stabilným, na ne
    /// nemusí čakať, kým predbehnú skúšobné.
    pub fn najvyssi_pre_kanal(&self) -> u64 {
        if self.skuska { self.najvyssi.max(self.najvyssi_skuska) } else { self.najvyssi }
    }

    /// Prijaté platne podpísané vydanie.
    pub fn prijmi(&mut self, skuska: bool, cas: u64) {
        let n = if skuska { &mut self.najvyssi_skuska } else { &mut self.najvyssi };
        *n = cas.max(*n);
    }

    /// Verzia s týmto časom sa už neponúkne.
    pub fn zakaz(&mut self, cas: u64) {
        if !self.zlyhane.contains(&cas) {
            self.zlyhane.push(cas);
        }
        if self.zlyhane.len() > ZLYHANYCH {
            self.zlyhane.remove(0);
        }
    }

    /// Nič rozrobené.
    pub fn ukonci_fazu(&mut self) {
        (self.faza, self.ciel, self.pokusy, self.starty) = (Faza::Ziadna, 0, 0, 0);
    }
}

/// Čo sa má stať pri spustení programu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriSpusteni {
    Pokracuj,
    /// nová verzia sa opakovane spustila a nikdy nenabehla
    Vrat,
}

impl Zaznam {
    /// Spúšťa sa program s časom zostavenia `cas` a žiadny strážca nebeží: dorieši krok, ktorý prerušil výpadok,
    /// a pri novej verzii spočíta spustenia bez potvrdenia.
    pub fn pri_spusteni(&mut self, cas: u64) -> PriSpusteni {
        match self.faza {
            Faza::Ziadna => {}
            Faza::Pripravene if self.ciel <= cas => self.ukonci_fazu(),
            Faza::Pripravene => {}
            // strážcu prerušil výpadok: podľa toho, ktorá verzia v počítači ostala
            Faza::Instaluje | Faza::Skusa if self.ciel == cas => {
                self.faza = Faza::PrveSpustenie;
                self.starty = 1;
            }
            Faza::Instaluje | Faza::Skusa => self.faza = Faza::Pripravene,
            Faza::PrveSpustenie if self.ciel != cas => self.ukonci_fazu(),
            Faza::PrveSpustenie => {
                self.starty = self.starty.saturating_add(1);
                if self.starty > POKUSOV {
                    return PriSpusteni::Vrat;
                }
            }
        }
        PriSpusteni::Pokracuj
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn plny() -> Zaznam {
        Zaznam {
            zapnute: false,
            skuska: true,
            kontrola: 5,
            najvyssi: 2000,
            najvyssi_skuska: 2100,
            caka_od: 7,
            odklad: Some((2000, 9000)),
            zlyhane: vec![1500, 1600],
            faza: Faza::Skusa,
            ciel: 2000,
            pokusy: 2,
            starty: 1,
            predosla: Some(Predosla { cas: 1000, blake3: Odtlacok::z(b"x") }),
            vysledok: Some(Vysledok::Vratene),
        }
    }

    #[test]
    fn tam_a_spat() {
        for z in [Zaznam::default(), plny()] {
            assert_eq!(Zaznam::z_textu(&z.do_textu()).unwrap(), z);
        }
        let t = plny().do_textu();
        assert_eq!(Zaznam::z_textu(&t.replace("najvyssi=2000", "najvyssi=2001")), None);
        assert_eq!(Zaznam::z_textu(&t[..t.len() - 3]), None);
        assert_eq!(Zaznam::z_textu(""), None);
        // riadok z novšej verzie (po návrate na staršiu) nevadí
        let telo = "nove=1\n".to_string() + t.rsplit_once("odtlacok=").unwrap().0;
        let novsi = format!("{telo}odtlacok={}\n", Odtlacok::z(telo.as_bytes()).sestnastkovo());
        assert_eq!(Zaznam::z_textu(&novsi).unwrap(), plny());
    }

    #[test]
    fn vypadok_uprostred() {
        let z = |faza, ciel, starty| Zaznam { faza, ciel, starty, ..Zaznam::default() };
        let po = |mut x: Zaznam, cas| {
            let p = x.pri_spusteni(cas);
            (p, x.faza, x.starty)
        };
        use PriSpusteni::*;
        // inštalátor stihol vymeniť program, alebo nestihol
        assert_eq!(po(z(Faza::Instaluje, 2000, 0), 2000), (Pokracuj, Faza::PrveSpustenie, 1));
        assert_eq!(po(z(Faza::Instaluje, 2000, 0), 1000), (Pokracuj, Faza::Pripravene, 0));
        assert_eq!(po(z(Faza::Skusa, 2000, 0), 2000), (Pokracuj, Faza::PrveSpustenie, 1));
        // človek medzitým nainštaloval novšiu sám
        assert_eq!(po(z(Faza::Pripravene, 2000, 0), 3000), (Pokracuj, Faza::Ziadna, 0));
        assert_eq!(po(z(Faza::PrveSpustenie, 2000, 2), 3000), (Pokracuj, Faza::Ziadna, 0));
        // štvrté spustenie bez potvrdenia vráti predošlú
        assert_eq!(po(z(Faza::PrveSpustenie, 2000, 2), 2000), (Pokracuj, Faza::PrveSpustenie, 3));
        assert_eq!(po(z(Faza::PrveSpustenie, 2000, 3), 2000).0, Vrat);
    }

    #[test]
    fn najvyssi_podla_kanala() {
        let mut z = Zaznam { skuska: true, ..Zaznam::default() };
        z.prijmi(true, 2000);
        z.prijmi(false, 1500);
        z.prijmi(true, 1000);
        assert_eq!(z.najvyssi_pre_kanal(), 2000);
        z.skuska = false;
        assert_eq!(z.najvyssi_pre_kanal(), 1500);
    }

    #[test]
    fn zlyhane_bez_opakovania() {
        let mut z = Zaznam::default();
        for i in [5, 5, 6] {
            z.zakaz(i);
        }
        assert_eq!(z.zlyhane, [5, 6]);
        (100..200).for_each(|i| z.zakaz(i));
        assert_eq!((z.zlyhane.len(), z.zlyhane.last()), (ZLYHANYCH, Some(&199)));
    }
}
