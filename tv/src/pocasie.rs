//! Okno prvého spustenia Počasia – výber miesta ovládačom: kraj → obec z miestneho zoznamu v krabičke (pri výbere sa
//! nič neposiela). Pri bežnom písme je všetko v jednom okne; pri väčšom písme (usporiadanie po radoch) v dvoch
//! krokoch – najprv text o súkromí, potom zoznamy – aby sa všetko zmestilo do bezpečnej plochy.
//!
//! Ovládanie: šípky hore a dole v zozname, vľavo a vpravo medzi krajmi, obcami a tlačidlami; OK na kraji → obce,
//! OK na obci → tlačidlo Zadať miesto, OK na ňom → [`VysledokOkna::Zadane`]; Bez počasia alebo Späť (v prvom
//! kroku) → [`VysledokOkna::BezPocasia`]. V dlhom zozname (Středočeský kraj má vyše 1 100 obcí) **CH+ / CH−
//! (Page Up / Page Down) o viditeľnú stranu**, **Home / End na prvú / poslednú položku** (H41, `tv::zoznam`) a
//! **číslice 2–9 skok na ďalšiu položku s písmenom** ako na klávesnici telefónu (návrh A).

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

/// Krok pri CH+ / CH− (položiek), kým okno nie je nakreslené; potom počet viditeľných riadkov zoznamu
/// ([`OknoPocasia::zapis_stranu`]).
pub const STRANA: usize = 20;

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
    /// H41: viditeľné riadky zoznamu (strana pri CH± / Page Up / Page Down) – zapíše ich kreslenie
    strana: std::cell::Cell<usize>,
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
            strana: std::cell::Cell::new(STRANA),
        }
    }

    /// H41: kreslenie zapíše, koľko riadkov zoznamu je na obrazovke – o toľko posunie CH± (Page Up / Page Down).
    pub fn zapis_stranu(&self, riadkov: usize) {
        self.strana.set(riadkov.max(1));
    }

    /// Strana pri CH± (Page Up / Page Down) – viditeľné riadky zoznamu.
    pub fn strana(&self) -> usize {
        self.strana.get()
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
            // strana (CH±, Page Up / Page Down), prvá / posledná (Home / End) a skok na písmeno (napísané alebo
            // číslica ako na telefóne) – `tv::zoznam`
            (k, Kraje) if crate::zoznam::je_presun(k) || crate::zoznam::je_skok(k) => {
                let novy = crate::zoznam::presun(k, self.kraj, self.kraje.len(), self.strana())
                    .or_else(|| crate::zoznam::skok(self.kraje.iter().map(|k| k.kraj.as_str()), self.kraj, k))
                    .unwrap_or(self.kraj);
                if novy == self.kraj {
                    return VysledokOkna::Nic;
                }
                self.kraj = novy;
                self.obec = 0;
                VysledokOkna::Prekresli
            }
            (k, Obce) if crate::zoznam::je_presun(k) || crate::zoznam::je_skok(k) => {
                let obce = &self.kraje[self.kraj].obce;
                let novy = crate::zoznam::presun(k, self.obec, obce.len(), self.strana())
                    .or_else(|| crate::zoznam::skok(obce.iter().map(|o| o.as_str()), self.obec, k))
                    .unwrap_or(self.obec);
                if novy == self.obec {
                    return VysledokOkna::Nic;
                }
                self.obec = novy;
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
    fn strana_a_skok_na_pismeno() {
        let obce: Vec<String> =
            (0..50).map(|i| format!("Obec {i:02}")).chain(["Čachtice".into(), "Žilina".into()]).collect();
        let mut o = OknoPocasia::nove(vec![KrajObce { kraj: "Veľký".into(), obce }], false);
        o.kluc(Kluc::Ok);
        assert_eq!(o.kluc(Kluc::StranaDole), VysledokOkna::Prekresli);
        assert_eq!(o.vyber(), (0, STRANA));
        o.kluc(Kluc::StranaDole);
        o.kluc(Kluc::StranaDole);
        assert_eq!(o.vyber(), (0, 51));
        assert_eq!(o.kluc(Kluc::StranaDole), VysledokOkna::Nic);
        o.kluc(Kluc::StranaHore);
        assert_eq!(o.vyber(), (0, 31));
        // 2 = a b c → Čachtice (č bez diakritiky = c); 9 = w x y z → Žilina; 6 = m n o → Obec 00 (dokola)
        o.kluc(Kluc::Cislica(2));
        assert_eq!(o.vyber(), (0, 50));
        o.kluc(Kluc::Cislica(9));
        assert_eq!(o.vyber(), (0, 51));
        o.kluc(Kluc::Cislica(6));
        assert_eq!(o.vyber(), (0, 0));
        assert_eq!(o.kluc(Kluc::Cislica(1)), VysledokOkna::Nic);
        // napísané písmeno z klávesnice (vlastník 6. 12.): Ž → Žilina, c → Čachtice, o → Obec 00, opakované o → 01
        o.kluc(Kluc::Znak('Ž'));
        assert_eq!(o.vyber(), (0, 51));
        o.kluc(Kluc::Znak('c'));
        assert_eq!(o.vyber(), (0, 50));
        o.kluc(Kluc::Znak('o'));
        assert_eq!(o.vyber(), (0, 0));
        o.kluc(Kluc::Znak('o'));
        assert_eq!(o.vyber(), (0, 1));
        assert_eq!(o.kluc(Kluc::Znak('q')), VysledokOkna::Nic);
        // H41: Home / End – prvá / posledná obec; na kraji nič
        assert_eq!(o.kluc(Kluc::Koniec), VysledokOkna::Prekresli);
        assert_eq!(o.vyber(), (0, 51));
        assert_eq!(o.kluc(Kluc::Koniec), VysledokOkna::Nic);
        assert_eq!(o.kluc(Kluc::Zaciatok), VysledokOkna::Prekresli);
        assert_eq!(o.vyber(), (0, 0));
        assert_eq!(o.kluc(Kluc::Zaciatok), VysledokOkna::Nic);
        assert_eq!(o.kluc(Kluc::StranaHore), VysledokOkna::Nic);
        // strana = viditeľné riadky, ktoré zapísalo kreslenie
        o.zapis_stranu(7);
        o.kluc(Kluc::StranaDole);
        assert_eq!(o.vyber(), (0, 7));
        o.kluc(Kluc::StranaDole);
        assert_eq!(o.vyber(), (0, 14));
        o.kluc(Kluc::StranaHore);
        assert_eq!(o.vyber(), (0, 7));
        // v krajoch tiež (jediný kraj – nič)
        o.kluc(Kluc::Vlavo);
        assert_eq!(o.kluc(Kluc::Koniec), VysledokOkna::Nic);
        assert_eq!(crate::zoznam::prve_pismeno("Ňa"), Some('n'));
        assert_eq!(crate::zoznam::prve_pismeno("Ôsmy"), Some('o'));
    }

    #[test]
    fn viditelne_okno_zoznamu() {
        assert_eq!(prvy_viditelny(0, 3, 5), 0);
        assert_eq!(prvy_viditelny(0, 20, 5), 0);
        assert_eq!(prvy_viditelny(10, 20, 5), 8);
        assert_eq!(prvy_viditelny(19, 20, 5), 15);
    }
}
