//! **Ovládanie TV programu** – dohoda s Večernicou (27. 12. 2026), rovnaká na každom zariadení:
//!
//! | tlačidlo | čo robí |
//! |---|---|
//! | šípky | presun na najbližší prvok v danom smere |
//! | OK | otvorí prvok (podrobnosti relácie) |
//! | Späť | zavrie okno, inak vráti na ponuku zobrazení |
//! | 1 – 6 | prepne zobrazenie (Teraz, Prehľad, Stĺpce, Témy, Zoznam, Jedálniček) |
//! | žlté (klávesnica O) | označí / odznačí reláciu na stiahnutie ([`crate::oznacene::Oznacene::prepni`]) |
//!
//! Tu sú len typy a prevod kláves podľa `03-data/zobrazenie/ovladanie.json` Večernice (OK aj medzera, označiť
//! aj `o`); pohyb šípkami je v [`crate::pohyb`], obrazovky sú v balíku `orchidea-tv` (`tvprogram`).

/// Zobrazenie TV programu (číslo = tlačidlo 1 – 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zobrazenie {
    /// čo beží teraz a ďalej
    Teraz,
    /// prehľad s časovou šošovkou
    Prehlad,
    /// stĺpce staníc
    Stlpce,
    /// témy (filmy, krimi, dokumenty …)
    Temy,
    /// zoznam
    Zoznam,
    /// TV jedálniček
    Jedalnicek,
}

impl Zobrazenie {
    pub const VSETKY: [Zobrazenie; 6] = [
        Zobrazenie::Teraz,
        Zobrazenie::Prehlad,
        Zobrazenie::Stlpce,
        Zobrazenie::Temy,
        Zobrazenie::Zoznam,
        Zobrazenie::Jedalnicek,
    ];

    /// Číslo tlačidla 1 – 6.
    pub fn cislo(self) -> u8 {
        Zobrazenie::VSETKY.iter().position(|z| *z == self).map_or(1, |i| i as u8 + 1)
    }

    pub fn z_cisla(c: u8) -> Option<Zobrazenie> {
        Zobrazenie::VSETKY.get(usize::from(c).checked_sub(1)?).copied()
    }

    /// Identifikátor Večernice (`teraz`, `sosovka`, `stlpce`, `temy`, `zoznam`, `vecer`).
    pub fn id(self) -> &'static str {
        match self {
            Zobrazenie::Teraz => "teraz",
            Zobrazenie::Prehlad => "sosovka",
            Zobrazenie::Stlpce => "stlpce",
            Zobrazenie::Temy => "temy",
            Zobrazenie::Zoznam => "zoznam",
            Zobrazenie::Jedalnicek => "vecer",
        }
    }

    /// Názov na obrazovku.
    pub fn nazov(self) -> &'static str {
        match self {
            Zobrazenie::Teraz => "Teraz",
            Zobrazenie::Prehlad => "Prehľad",
            Zobrazenie::Stlpce => "Stĺpce",
            Zobrazenie::Temy => "Témy",
            Zobrazenie::Zoznam => "Zoznam",
            Zobrazenie::Jedalnicek => "Jedálniček",
        }
    }
}

/// Smer šípky.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Smer {
    Vlavo,
    Vpravo,
    Hore,
    Dole,
}

/// Povel ovládania.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Povel {
    /// presun na najbližší prvok v smere
    Presun(Smer),
    /// otvoriť prvok
    Ok,
    /// zavrieť okno alebo späť na ponuku zobrazení
    Spat,
    /// prepnúť zobrazenie
    Zobraz(Zobrazenie),
    /// označiť / odznačiť reláciu (žlté tlačidlo)
    Oznac,
}

/// Kláves alebo tlačidlo, ako ho hlási hostiteľ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Klaves {
    Sipka(Smer),
    Ok,
    Spat,
    /// farebné tlačidlo ovládača: 0 červené, 1 zelené, 2 žlté, 3 modré
    Farebne(u8),
    /// znak z klávesnice
    Znak(char),
}

/// Povel pre kláves; `None` = TV program ho nepoužíva.
pub fn povel(k: Klaves) -> Option<Povel> {
    match k {
        Klaves::Sipka(s) => Some(Povel::Presun(s)),
        Klaves::Ok => Some(Povel::Ok),
        Klaves::Spat => Some(Povel::Spat),
        Klaves::Farebne(2) => Some(Povel::Oznac),
        Klaves::Farebne(_) => None,
        Klaves::Znak('o' | 'O') => Some(Povel::Oznac),
        Klaves::Znak(' ') => Some(Povel::Ok),
        Klaves::Znak(c) => c.to_digit(10).and_then(|d| Zobrazenie::z_cisla(d as u8)).map(Povel::Zobraz),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn klavesy() {
        assert_eq!(povel(Klaves::Znak('O')), Some(Povel::Oznac));
        assert_eq!(povel(Klaves::Farebne(2)), Some(Povel::Oznac));
        assert_eq!(povel(Klaves::Znak('6')), Some(Povel::Zobraz(Zobrazenie::Jedalnicek)));
        assert_eq!(povel(Klaves::Znak('7')), None);
        assert_eq!(povel(Klaves::Znak('0')), None);
        assert_eq!(Zobrazenie::Prehlad.cislo(), 2);
    }
}
