//! **Značka „Máš v Kinovni“:** porovnanie relácií s titulmi servera, celé v tomto počítači.

use super::StavKinovny;
use lyra_s3::ZapnuteTituly;
use orchidea_tvprogram::text::kluc_nazvu;
use orchidea_tvprogram::{DruhTitulu, Index, Relacia};
use std::collections::HashSet;

/// Porovnanie relácií s titulmi servera.
#[derive(Debug, Default)]
pub struct Hladac {
    verzia: u64,
    index: Index,
    /// filmy podľa názvu a pôvodného názvu, keď program nepovie rok
    dvojice: HashSet<(String, String)>,
}

impl Hladac {
    /// Nové tituly, ak sa odvtedy zmenili.
    pub fn obnov(&mut self, s: &StavKinovny) {
        if self.verzia == s.verzia {
            return;
        }
        self.verzia = s.verzia;
        // ten istý film dva razy (dve verzie) nie je nejasná zhoda
        let mut videne = HashSet::new();
        let tituly = s.tituly.iter().filter(|t| {
            videne.insert((t.druh == DruhTitulu::Serial, kluc_nazvu(&t.nazov), kluc_nazvu(&t.povodny), t.rok))
        });
        self.index = Index::novy(tituly.cloned());
        self.dvojice = s
            .tituly
            .iter()
            .filter(|t| t.druh == DruhTitulu::Film)
            .map(|t| (kluc_nazvu(&t.nazov), kluc_nazvu(&t.povodny)))
            .filter(|(a, b)| !a.is_empty() && !b.is_empty() && a != b)
            .collect();
    }

    /// Je relácia medzi titulmi servera, ako film alebo ako seriál (o jednotlivom diele zoznam nevie)? Neistá
    /// zhoda = nie.
    pub fn najdi(&mut self, r: &Relacia, z: ZapnuteTituly) -> Option<DruhTitulu> {
        if self.index.tituly().is_empty() {
            return None;
        }
        let dvojica = |p: &String| self.dvojice.contains(&(kluc_nazvu(&r.nazov), kluc_nazvu(p)));
        let druh = match self.index.najdi(r) {
            Some(t) => t.druh,
            None if r.rok.is_none()
                && r.cast.is_none()
                && r.seria.is_none()
                && r.povodny.as_ref().is_some_and(dvojica) =>
            {
                DruhTitulu::Film
            }
            None => return None,
        };
        let zapnuty = if druh == DruhTitulu::Film { z.filmy } else { z.serialy };
        zapnuty.then_some(druh)
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_tvprogram::{Druh, Titul};
    use std::sync::Arc;

    #[test]
    fn znacka_len_pri_istej_zhode() {
        let t = |druh, nazov: &str, povodny: &str, rok| Titul {
            druh,
            cislo: 0,
            nazov: nazov.into(),
            povodny: povodny.into(),
            rok: Some(rok),
            tmdb: None,
            imdb: None,
            hodnotenie: None,
            dlzka: None,
            opis: None,
        };
        let tituly = vec![
            t(DruhTitulu::Film, "Lipa a javor", "Linden and Maple", 2019),
            t(DruhTitulu::Film, "Lipa a javor", "Linden and Maple", 2019),
            t(DruhTitulu::Film, "Dub", "", 1998),
            t(DruhTitulu::Serial, "Záhradníci", "Gardeners", 2010),
        ];
        let mut h = Hladac::default();
        h.obnov(&StavKinovny { tituly: Arc::new(tituly), verzia: 1, ..Default::default() });
        let obe = ZapnuteTituly { filmy: true, serialy: true };
        let r = |druh, nazov: &str, povodny: Option<&str>, rok| Relacia {
            povodny: povodny.map(Into::into),
            rok,
            ..Relacia::nova("1", "a", 0, 6_000, nazov, druh)
        };
        let film = Some(DruhTitulu::Film);
        assert_eq!(
            h.najdi(&r(Druh::Film, "LIPA A JAVOR", None, Some(2020)), obe),
            film,
            "dve verzie, rok ±1"
        );
        assert_eq!(h.najdi(&r(Druh::Film, "Lipa a javor", None, Some(1975)), obe), None, "iný film");
        assert_eq!(h.najdi(&r(Druh::Film, "Dub", None, None), obe), None, "bez roku len názov nestačí");
        assert_eq!(h.najdi(&r(Druh::Film, "Lipa a javor", Some("Linden and Maple"), None), obe), film);
        let mut diel = r(Druh::Serial, "Záhradníci III (12)", None, None);
        diel.cast = Some(12);
        assert_eq!(h.najdi(&diel, obe), Some(DruhTitulu::Serial));
        assert_eq!(h.najdi(&diel, ZapnuteTituly { filmy: true, serialy: false }), None, "seriály vypnuté");
    }
}
