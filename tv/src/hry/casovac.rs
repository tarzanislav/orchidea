//! **Čas kola** (H436, kap. 5.1; WCAG 2.2.1 – čas sa dá vypnúť alebo predĺžiť): vypnutý / normálny / ×2 / ×3.
//! Hostiteľ posiela tik len vtedy, keď čas beží (pri pauze nič); pruh času sa prekreslí najviac 2× za sekundu
//! (chladný systém, kap. 5.6).

/// Voľba času kola.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VolbaCasu {
    Vypnuty,
    #[default]
    Normalny,
    Dvojnasobny,
    Trojnasobny,
}

impl VolbaCasu {
    pub const VSETKY: [VolbaCasu; 4] =
        [VolbaCasu::Vypnuty, VolbaCasu::Normalny, VolbaCasu::Dvojnasobny, VolbaCasu::Trojnasobny];

    /// Násobok normálneho času (`None` = bez času).
    pub fn nasobok(self) -> Option<u32> {
        match self {
            VolbaCasu::Vypnuty => None,
            VolbaCasu::Normalny => Some(1),
            VolbaCasu::Dvojnasobny => Some(2),
            VolbaCasu::Trojnasobny => Some(3),
        }
    }

    pub fn kluc_textu(self) -> &'static str {
        match self {
            VolbaCasu::Vypnuty => "hry.cas.vypnuty",
            VolbaCasu::Normalny => "hry.cas.normalny",
            VolbaCasu::Dvojnasobny => "hry.cas.dvojnasobny",
            VolbaCasu::Trojnasobny => "hry.cas.trojnasobny",
        }
    }
}

/// Najmenší odstup prekreslenia pruhu času (ms).
pub const PREKRESLENIE_MS: u32 = 500;

/// Výsledok tiku.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tik {
    /// nič sa nemení na obraze
    Nic,
    /// prekresliť pruh času
    Pruh,
    /// čas vypršal
    Koniec,
}

/// Čas jedného kola.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Casovac {
    celkom_ms: Option<u32>,
    uplynulo_ms: u32,
    nakreslene_ms: u32,
    beziaci: bool,
}

impl Casovac {
    /// Kolo s normálnym časom `normalny_ms` a voľbou hráča; bez času, ak ho profil nedovolí.
    pub fn novy(normalny_ms: u32, volba: VolbaCasu, cas_povoleny: bool) -> Casovac {
        let celkom_ms =
            if cas_povoleny { volba.nasobok().map(|n| normalny_ms.saturating_mul(n)) } else { None };
        Casovac { celkom_ms, uplynulo_ms: 0, nakreslene_ms: 0, beziaci: celkom_ms.is_some() }
    }

    /// Má kolo čas? (Bez času hostiteľ tiky neposiela vôbec.)
    pub fn ma_cas(&self) -> bool {
        self.celkom_ms.is_some()
    }

    /// Beží? (Pri pauze a po konci nie – hostiteľ neposiela tiky.)
    pub fn bezi(&self) -> bool {
        self.beziaci
    }

    pub fn pauza(&mut self, pauza: bool) {
        self.beziaci = !pauza && self.celkom_ms.is_some_and(|c| self.uplynulo_ms < c);
    }

    pub fn tik(&mut self, ms: u32) -> Tik {
        let Some(celkom) = self.celkom_ms else { return Tik::Nic };
        if !self.beziaci {
            return Tik::Nic;
        }
        self.uplynulo_ms = self.uplynulo_ms.saturating_add(ms).min(celkom);
        if self.uplynulo_ms >= celkom {
            self.beziaci = false;
            self.nakreslene_ms = celkom;
            return Tik::Koniec;
        }
        if self.uplynulo_ms - self.nakreslene_ms >= PREKRESLENIE_MS {
            self.nakreslene_ms = self.uplynulo_ms;
            return Tik::Pruh;
        }
        Tik::Nic
    }

    /// Zvyšný podiel času na pruhu (1 = plný) podľa naposledy nakresleného stavu.
    pub fn zvysok(&self) -> f32 {
        match self.celkom_ms {
            Some(c) if c > 0 => 1.0 - self.nakreslene_ms as f32 / c as f32,
            _ => 1.0,
        }
    }

    /// Zvyšný čas (ms).
    pub fn zvysne_ms(&self) -> Option<u32> {
        self.celkom_ms.map(|c| c - self.uplynulo_ms)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn cas_kola_pruh_a_pauza() {
        let mut c = Casovac::novy(10_000, VolbaCasu::Dvojnasobny, true);
        assert_eq!(c.zvysne_ms(), Some(20_000));
        assert_eq!(c.tik(100), Tik::Nic);
        assert_eq!(c.tik(400), Tik::Pruh, "pruh najviac 2× za sekundu");
        assert_eq!(c.tik(300), Tik::Nic);
        c.pauza(true);
        assert!(!c.bezi());
        assert_eq!(c.tik(5_000), Tik::Nic, "pri pauze čas stojí");
        c.pauza(false);
        assert_eq!(c.tik(19_200), Tik::Koniec);
        assert_eq!(c.zvysok(), 0.0);
        assert!(!c.bezi());
        c.pauza(false);
        assert!(!c.bezi(), "po konci sa už nespustí");
        // bez času: Pokojné tempo alebo voľba Vypnutý
        let bez = Casovac::novy(10_000, VolbaCasu::Normalny, false);
        assert!(!bez.ma_cas() && !bez.bezi());
        let mut bez = Casovac::novy(10_000, VolbaCasu::Vypnuty, true);
        assert_eq!(bez.tik(60_000), Tik::Nic);
        assert_eq!(bez.zvysok(), 1.0);
    }
}
