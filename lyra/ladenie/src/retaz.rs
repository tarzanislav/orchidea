//! **Preladenie** (H433, časť 1): reťaz vokodér → prevzorkovač pre posun výšky o pomer (440 → 432 Hz: 54/55).
//!
//! - **Verné preladenie** (`zachovat_tempo = false`, súbory – rozhodnutie vlastníka 25. 12.): len prevzorkovanie,
//!   tón × pomer, skladba o 1/pomer dlhšia (4 min → +4,4 s pri 54/55). Najvernejšie (zvyšok pod −100 dB do 10 kHz).
//! - **Zachovať tempo** (`zachovat_tempo = true`, rádiá vždy, súbory voliteľne): vokodér skráti časovú mierku na
//!   α = pomer a prevzorkovač ju natiahne späť – dĺžka a tempo ostanú, tón × pomer.

use crate::prevzorkovanie::Prevzorkovac;
use crate::vokoder::Vokoder;

/// Preladenie prúdu prekladaných kanálov.
#[derive(Clone, Debug)]
pub struct Preladenie {
    vokoder: Option<Vokoder>,
    prevzorkovac: Prevzorkovac,
    medzi: Vec<f32>,
}

impl Preladenie {
    /// Posun výšky o `pomer` (cieľová / zdrojová frekvencia, 0,9–1,1).
    pub fn nove(kanaly: usize, pomer: f64, zachovat_tempo: bool) -> Preladenie {
        assert!((0.9..=1.1).contains(&pomer), "pomer preladenia");
        Preladenie {
            vokoder: zachovat_tempo.then(|| Vokoder::novy(kanaly, pomer)),
            prevzorkovac: Prevzorkovac::novy(kanaly, pomer),
            medzi: Vec::new(),
        }
    }

    pub fn spracuj(&mut self, vstup: &[f32], vystup: &mut Vec<f32>) {
        match self.vokoder.as_mut() {
            Some(v) => {
                self.medzi.clear();
                v.spracuj(vstup, &mut self.medzi);
                self.prevzorkovac.spracuj(&self.medzi, vystup);
            }
            None => self.prevzorkovac.spracuj(vstup, vystup),
        }
    }

    pub fn dokonci(&mut self, vystup: &mut Vec<f32>) {
        if let Some(v) = self.vokoder.as_mut() {
            self.medzi.clear();
            v.dokonci(&mut self.medzi);
            self.prevzorkovac.spracuj(&self.medzi, vystup);
        }
        self.prevzorkovac.dokonci(vystup);
    }
}
