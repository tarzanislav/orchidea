//! Okno prvého spustenia Počasia – výber miesta ovládačom: kraj → obec z miestneho zoznamu v krabičke (pri výbere sa
//! nič neposiela). Pri bežnom písme je všetko v jednom okne; pri väčšom písme (usporiadanie po radoch) v dvoch
//! krokoch – najprv text o súkromí, potom zoznamy – aby sa všetko zmestilo do bezpečnej plochy.
//!
//! Ovládanie: šípky hore a dole v zozname, vľavo a vpravo medzi krajmi, obcami a tlačidlami; OK na kraji → obce,
//! OK na obci → tlačidlo Zadať miesto, OK na ňom → [`VysledokOkna::Zadane`]; Bez počasia alebo Späť (v prvom
//! kroku) → [`VysledokOkna::BezPocasia`].

use crate::udalosti::Kluc;

/// Kraj a jeho obce (miestny zoznam – dodá systém).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KrajObce {
    pub kraj: String,
    pub obce: Vec<String>,
}

/// Čo je v okne zamerané.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZameranieOkna {
    Kraje,
    Obce,
    ZadatMiesto,
    BezPocasia,
}

/// Výsledok klávesu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VysledokOkna {
    Nic,
    /// zmena v okne – prekresliť okno
    Prekresli,
    /// miesto zadané: index kraja a obce v zozname
    Zadane {
        kraj: usize,
        obec: usize,
    },
    BezPocasia,
}

/// Stav okna prvého spustenia Počasia.
#[derive(Debug, Clone, PartialEq)]
pub struct OknoPocasia {
    kraje: Vec<KrajObce>,
    kraj: usize,
    obec: usize,
    zameranie: ZameranieOkna,
    dva_kroky: bool,
    /// krok 1 – text o súkromí (len pri dvoch krokoch)
    krok_sukromie: bool,
}

impl OknoPocasia {
    /// Nové okno; `dva_kroky` pri väčšom písme (`Usporiadanie::Riadky`).
    pub fn nove(kraje: Vec<KrajObce>, dva_kroky: bool) -> OknoPocasia {
        OknoPocasia {
            kraje,
            kraj: 0,
            obec: 0,
            zameranie: if dva_kroky { ZameranieOkna::ZadatMiesto } else { ZameranieOkna::Kraje },
            dva_kroky,
            krok_sukromie: dva_kroky,
        }
    }

    pub fn kraje(&self) -> &[KrajObce] {
        &self.kraje
    }
    /// Vybraný kraj a obec (index).
    pub fn vyber(&self) -> (usize, usize) {
        (self.kraj, self.obec)
    }
    pub fn zameranie(&self) -> ZameranieOkna {
        self.zameranie
    }
    /// Pri dvoch krokoch: je zobrazený prvý krok (text o súkromí)?
    pub fn krok_sukromie(&self) -> bool {
        self.krok_sukromie
    }
    pub fn dva_kroky(&self) -> bool {
        self.dva_kroky
    }
    /// Sú v okne zoznamy (jedno okno alebo druhý krok)?
    pub fn zoznamy(&self) -> bool {
        !self.krok_sukromie
    }

    fn obce(&self) -> usize {
        self.kraje.get(self.kraj).map_or(0, |k| k.obce.len())
    }

    fn zmen(&mut self, z: ZameranieOkna) -> VysledokOkna {
        if z == self.zameranie {
            return VysledokOkna::Nic;
        }
        self.zameranie = z;
        VysledokOkna::Prekresli
    }

    /// Odozva na kláves ovládača.
    pub fn kluc(&mut self, k: Kluc) -> VysledokOkna {
        use ZameranieOkna::*;
        if self.krok_sukromie {
            return match (k, self.zameranie) {
                (Kluc::Vlavo, BezPocasia) => self.zmen(ZadatMiesto),
                (Kluc::Vpravo, ZadatMiesto) => self.zmen(BezPocasia),
                (Kluc::Ok, ZadatMiesto) => {
                    self.krok_sukromie = false;
                    self.zameranie = Kraje;
                    VysledokOkna::Prekresli
                }
                (Kluc::Ok, BezPocasia) | (Kluc::Spat, _) => VysledokOkna::BezPocasia,
                _ => VysledokOkna::Nic,
            };
        }
        match (k, self.zameranie) {
            (Kluc::Hore, Kraje) if self.kraj > 0 => {
                self.kraj -= 1;
                self.obec = 0;
                VysledokOkna::Prekresli
            }
            (Kluc::Dole, Kraje) if self.kraj + 1 < self.kraje.len() => {
                self.kraj += 1;
                self.obec = 0;
                VysledokOkna::Prekresli
            }
            (Kluc::Hore, Obce) if self.obec > 0 => {
                self.obec -= 1;
                VysledokOkna::Prekresli
            }
            (Kluc::Dole, Obce) if self.obec + 1 < self.obce() => {
                self.obec += 1;
                VysledokOkna::Prekresli
            }
            // z konca zoznamu nadol na tlačidlá, z tlačidiel nahor späť do obcí
            (Kluc::Dole, Kraje | Obce) => self.zmen(ZadatMiesto),
            (Kluc::Hore, ZadatMiesto | BezPocasia) => self.zmen(Obce),
            (Kluc::Vpravo, Kraje) | (Kluc::Ok, Kraje) if self.obce() > 0 => self.zmen(Obce),
            (Kluc::Vlavo, Obce) => self.zmen(Kraje),
            (Kluc::Ok, Obce) => self.zmen(ZadatMiesto),
            (Kluc::Vpravo, ZadatMiesto) => self.zmen(BezPocasia),
            (Kluc::Vlavo, BezPocasia) => self.zmen(ZadatMiesto),
            (Kluc::Ok, ZadatMiesto) if self.obce() > 0 => {
                VysledokOkna::Zadane { kraj: self.kraj, obec: self.obec }
            }
            (Kluc::Ok, BezPocasia) => VysledokOkna::BezPocasia,
            (Kluc::Spat, _) if self.dva_kroky => {
                self.krok_sukromie = true;
                self.zameranie = ZadatMiesto;
                VysledokOkna::Prekresli
            }
            (Kluc::Spat, _) => VysledokOkna::BezPocasia,
            _ => VysledokOkna::Nic,
        }
    }
}

/// Prvý viditeľný riadok zoznamu dĺžky `dlzka` s `riadkov` viditeľnými tak, aby bol `vybrany` v strede (pri
/// začiatku a konci zoznamu bez prázdneho miesta).
pub fn prvy_viditelny(vybrany: usize, dlzka: usize, riadkov: usize) -> usize {
    if dlzka <= riadkov {
        return 0;
    }
    vybrany.saturating_sub(riadkov / 2).min(dlzka - riadkov)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn zoznam() -> Vec<KrajObce> {
        let k = |n: &str, o: &[&str]| KrajObce {
            kraj: n.into(),
            obce: o.iter().map(|s| s.to_string()).collect(),
        };
        vec![k("A", &["a1", "a2", "a3"]), k("B", &["b1", "b2"]), k("C", &[])]
    }

    #[test]
    fn jedno_okno_kraj_obec_zadane() {
        let mut o = OknoPocasia::nove(zoznam(), false);
        assert_eq!(o.zameranie(), ZameranieOkna::Kraje);
        assert_eq!(o.kluc(Kluc::Hore), VysledokOkna::Nic);
        assert_eq!(o.kluc(Kluc::Dole), VysledokOkna::Prekresli);
        assert_eq!(o.vyber(), (1, 0));
        assert_eq!(o.kluc(Kluc::Ok), VysledokOkna::Prekresli);
        assert_eq!(o.zameranie(), ZameranieOkna::Obce);
        o.kluc(Kluc::Dole);
        assert_eq!(o.vyber(), (1, 1));
        // koniec zoznamu obcí → tlačidlá
        assert_eq!(o.kluc(Kluc::Dole), VysledokOkna::Prekresli);
        assert_eq!(o.zameranie(), ZameranieOkna::ZadatMiesto);
        assert_eq!(o.kluc(Kluc::Ok), VysledokOkna::Zadane { kraj: 1, obec: 1 });
        o.kluc(Kluc::Vpravo);
        assert_eq!(o.kluc(Kluc::Ok), VysledokOkna::BezPocasia);
        assert_eq!(o.kluc(Kluc::Spat), VysledokOkna::BezPocasia);
    }

    #[test]
    fn kraj_bez_obci_sa_neda_potvrdit() {
        let mut o = OknoPocasia::nove(zoznam(), false);
        o.kluc(Kluc::Dole);
        o.kluc(Kluc::Dole);
        assert_eq!(o.vyber(), (2, 0));
        assert_eq!(o.kluc(Kluc::Vpravo), VysledokOkna::Nic);
        o.kluc(Kluc::Dole);
        assert_eq!(o.zameranie(), ZameranieOkna::ZadatMiesto);
        assert_eq!(o.kluc(Kluc::Ok), VysledokOkna::Nic);
    }

    #[test]
    fn dva_kroky_pri_vacsom_pisme() {
        let mut o = OknoPocasia::nove(zoznam(), true);
        assert!(o.krok_sukromie() && !o.zoznamy());
        assert_eq!(o.zameranie(), ZameranieOkna::ZadatMiesto);
        assert_eq!(o.kluc(Kluc::Dole), VysledokOkna::Nic);
        assert_eq!(o.kluc(Kluc::Ok), VysledokOkna::Prekresli);
        assert!(o.zoznamy());
        assert_eq!(o.zameranie(), ZameranieOkna::Kraje);
        // Späť v druhom kroku → späť na text o súkromí
        assert_eq!(o.kluc(Kluc::Spat), VysledokOkna::Prekresli);
        assert!(o.krok_sukromie());
        assert_eq!(o.kluc(Kluc::Spat), VysledokOkna::BezPocasia);
    }

    #[test]
    fn viditelne_okno_zoznamu() {
        assert_eq!(prvy_viditelny(0, 3, 5), 0);
        assert_eq!(prvy_viditelny(0, 20, 5), 0);
        assert_eq!(prvy_viditelny(10, 20, 5), 8);
        assert_eq!(prvy_viditelny(19, 20, 5), 15);
    }
}
