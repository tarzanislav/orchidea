//! **Fázy hry a pauza** (H436, kap. 5.1 a 5.3): Úvod → Kolo → Vyhodnotenie → Výsledok. **Späť** počas kola
//! alebo vyhodnotenia otvorí pauzu s otázkou „Naozaj skončiť?“ (Pokračovať je zamerané – bezpečná voľba; Späť
//! v pauze pokračuje), na úvode a výsledku hru opustí; **Domov** hru opustí vždy. Ostatné klávesy idú hre.
//! Pri pauze hostiteľ neposiela tiky (čas kola stojí – [`super::casovac`]).

use crate::kreslenie::Vzhlad;
use crate::otazka::{Otazka, Volba};
use crate::texty::{self, Jazyk};
use crate::udalosti::Kluc;
use orchidea_vzhlad::kreslic::Kreslic;
use orchidea_vzhlad::miery::StupnicaTv;

/// Fáza hry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Faza {
    /// pravidlá, voľba profilu a úrovne, Štart
    #[default]
    Uvod,
    /// úloha alebo skladba
    Kolo,
    /// správne / nesprávne a prečo
    Vyhodnotenie,
    /// body, rekord, Znova · Iná úroveň · Späť
    Vysledok,
}

/// Čo urobil kláves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Odozva {
    /// kláves patrí hre
    Hra(Kluc),
    /// otvorila sa pauza (prekresliť, zastaviť čas a zvuk)
    Pauza,
    /// pohyb v pauze (prekresliť panel)
    Pohyb,
    /// pauza zavretá – pokračovať (prekresliť všetko)
    Pokracuj,
    /// opustiť hru (späť do záložky Hry)
    Skonci,
    /// nič
    Nic,
}

/// Rámec hry: fáza a pauza.
#[derive(Clone, Debug)]
pub struct Ramec {
    stupnica: StupnicaTv,
    faza: Faza,
    pauza: Option<Otazka>,
}

impl Ramec {
    pub fn novy(st: StupnicaTv) -> Ramec {
        Ramec { stupnica: st, faza: Faza::Uvod, pauza: None }
    }

    pub fn faza(&self) -> Faza {
        self.faza
    }

    /// Hra prešla do ďalšej fázy (pauza sa zavrie).
    pub fn nastav_fazu(&mut self, f: Faza) {
        self.faza = f;
        self.pauza = None;
    }

    pub fn v_pauze(&self) -> bool {
        self.pauza.is_some()
    }

    /// Otvorí pauzu (aj hostiteľ – napr. po 5 min nečinnosti, kap. 5.6).
    pub fn otvor_pauzu(&mut self, j: Jazyk) {
        if self.pauza.is_none() {
            self.pauza = Some(Otazka::nova(
                self.stupnica,
                texty::text(j, "hry.pauza.nadpis").to_string(),
                vec![texty::text(j, "hry.pauza.text").to_string()],
                vec![
                    texty::text(j, "hry.pauza.pokracovat").to_string(),
                    texty::text(j, "hry.pauza.skoncit").to_string(),
                ],
                0,
            ));
        }
    }

    pub fn kluc(&mut self, k: Kluc, j: Jazyk) -> Odozva {
        if let Some(p) = self.pauza.as_mut() {
            return match p.kluc(k) {
                Volba::Tlacidlo(1) => {
                    self.pauza = None;
                    Odozva::Skonci
                }
                Volba::Tlacidlo(_) | Volba::Spat => {
                    self.pauza = None;
                    Odozva::Pokracuj
                }
                Volba::Pohyb => Odozva::Pohyb,
                Volba::Nic => Odozva::Nic,
            };
        }
        match (k, self.faza) {
            (Kluc::Domov, _) => Odozva::Skonci,
            (Kluc::Spat, Faza::Kolo | Faza::Vyhodnotenie) => {
                self.otvor_pauzu(j);
                Odozva::Pauza
            }
            (Kluc::Spat, Faza::Uvod | Faza::Vysledok) => Odozva::Skonci,
            (k, _) => Odozva::Hra(k),
        }
    }

    /// Nakreslí panel pauzy (hostiteľ ho položí nad obraz hry), ak je otvorený.
    pub fn kresli_pauzu(&self, v: &Vzhlad, mierka: f32) -> Option<Kreslic> {
        self.pauza.as_ref().map(|p| p.kresli(v, mierka))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_vzhlad::miery::{MeraniaObrazovky, VelkostPisma};

    fn ramec() -> Ramec {
        Ramec::novy(StupnicaTv::pre(&MeraniaObrazovky::z_edid(95, 54, VelkostPisma::Bezne)))
    }

    #[test]
    fn faza_pauza_a_koniec() {
        let mut r = ramec();
        let j = Jazyk::Sk;
        assert_eq!(r.faza(), Faza::Uvod);
        assert_eq!(r.kluc(Kluc::Ok, j), Odozva::Hra(Kluc::Ok));
        assert_eq!(r.kluc(Kluc::Spat, j), Odozva::Skonci, "na úvode Späť opustí hru");
        r.nastav_fazu(Faza::Kolo);
        assert_eq!(r.kluc(Kluc::Spat, j), Odozva::Pauza);
        assert!(r.v_pauze());
        assert_eq!(r.kluc(Kluc::Cislica(1), j), Odozva::Nic, "v pauze nejde kláves hre");
        assert_eq!(r.kluc(Kluc::Ok, j), Odozva::Pokracuj, "zamerané je Pokračovať");
        assert_eq!(r.kluc(Kluc::Spat, j), Odozva::Pauza);
        assert_eq!(r.kluc(Kluc::Spat, j), Odozva::Pokracuj, "Späť v pauze pokračuje");
        r.kluc(Kluc::Spat, j);
        assert_eq!(r.kluc(Kluc::Vpravo, j), Odozva::Pohyb);
        assert_eq!(r.kluc(Kluc::Ok, j), Odozva::Skonci);
        assert!(!r.v_pauze());
        r.nastav_fazu(Faza::Vysledok);
        assert_eq!(r.kluc(Kluc::Spat, j), Odozva::Skonci);
        assert_eq!(r.kluc(Kluc::Domov, j), Odozva::Skonci);
        r.nastav_fazu(Faza::Kolo);
        r.otvor_pauzu(j);
        r.nastav_fazu(Faza::Vyhodnotenie);
        assert!(!r.v_pauze(), "nová fáza zavrie pauzu");
    }
}
