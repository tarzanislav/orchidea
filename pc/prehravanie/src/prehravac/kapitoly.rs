// SPDX-License-Identifier: Apache-2.0
//! Kapitoly diela pre časovú os a z nich úvod a záver seriálu, ktoré sa dajú preskočiť. Úvod a záver sa poznajú len
//! podľa názvu kapitoly; keď ich súbor nepomenuje, program si nič nedomýšľa.

use super::MS;
use orchidea_media::kontajner::Kapitola;

/// Úsek od začiatku diela v nanosekundách.
pub type Usek = (i64, i64);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kapitoly {
    /// v poradí, časy od začiatku diela; prázdne, keď je len jedna
    pub zoznam: Vec<Kapitola>,
    pub uvod: Option<Usek>,
    pub zaver: Option<Usek>,
}

/// Názvy bez čísel a znamienok, malými písmenami.
const UVOD: [&str; 14] = [
    "úvod",
    "úvodné titulky",
    "úvodná zvučka",
    "úvodní titulky",
    "znělka",
    "zvučka",
    "intro",
    "introduction",
    "opening",
    "opening credits",
    "opening titles",
    "main titles",
    "title sequence",
    "op",
];
const ZAVER: [&str; 12] = [
    "záver",
    "závěr",
    "záverečné titulky",
    "závěrečné titulky",
    "titulky",
    "credits",
    "end credits",
    "closing credits",
    "ending",
    "end titles",
    "outro",
    "ed",
];

/// Dlhšia kapitola s názvom Úvod je začiatok príbehu, kratšiu sa preskakovať neoplatí.
const UVOD_TRVA: std::ops::RangeInclusive<i64> = 5_000 * MS..=240_000 * MS;

fn nazov(k: &Kapitola) -> String {
    let t = k.nazov.as_deref().unwrap_or_default();
    t.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase()
}

impl Kapitoly {
    /// `zaciatok_ns` je čas média, ktorým sa dielo začína.
    pub fn nove(zo_suboru: &[Kapitola], zaciatok_ns: i64, trvanie_ns: Option<i64>) -> Self {
        let koniec = trvanie_ns.unwrap_or(i64::MAX);
        let mut zoznam: Vec<Kapitola> = Vec::new();
        for k in zo_suboru {
            let od_ns = k.od_ns.saturating_sub(zaciatok_ns).max(0);
            match zoznam.last_mut() {
                _ if od_ns >= koniec => {}
                // vnorená kapitola sa začína tam, kde jej rodič; stačí jedna, najlepšie pomenovaná
                Some(p) if p.od_ns == od_ns => p.nazov = p.nazov.take().or_else(|| k.nazov.clone()),
                _ => zoznam.push(Kapitola { od_ns, nazov: k.nazov.clone() }),
            }
        }
        if zoznam.len() < 2 {
            return Self::default();
        }
        let useky: Vec<(String, Usek)> = zoznam
            .iter()
            .enumerate()
            .map(|(i, k)| (nazov(k), (k.od_ns, zoznam.get(i + 1).map_or(koniec, |d| d.od_ns))))
            .collect();
        // bez dĺžky diela sa nevie, čo je jeho druhá polovica
        let polovica = trvanie_ns.map(|t| t / 2);
        let uvod = useky.iter().find(|(n, (od, po))| {
            UVOD.contains(&n.as_str())
                && polovica.is_none_or(|p| *od < p)
                && UVOD_TRVA.contains(&po.saturating_sub(*od))
        });
        let zaver = useky
            .iter()
            .rfind(|(n, (od, _))| ZAVER.contains(&n.as_str()) && polovica.is_some_and(|p| *od >= p));
        let (uvod, zaver) = (uvod.map(|u| u.1), zaver.map(|u| u.1));
        Self { zoznam, uvod, zaver }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    const S: i64 = 1_000 * MS;

    fn k(v: &[(i64, &str)], zaciatok: i64, trvanie: Option<i64>) -> Kapitoly {
        let v: Vec<_> = v
            .iter()
            .map(|(s, n)| Kapitola { od_ns: s * S, nazov: (!n.is_empty()).then(|| n.to_string()) })
            .collect();
        Kapitoly::nove(&v, zaciatok * S, trvanie.map(|t| t * S))
    }

    #[test]
    fn uvod_a_zaver_podla_nazvu() {
        let x = k(
            &[(0, "Predtým"), (40, "Opening 1"), (130, ""), (2_500, "End Credits"), (2_580, "Ukážka")],
            0,
            Some(2_600),
        );
        assert_eq!((x.uvod, x.zaver), (Some((40 * S, 130 * S)), Some((2_500 * S, 2_580 * S))));
        assert_eq!(x.zoznam.len(), 5);
        // záver je po koniec, keď po ňom nič nie je
        let x = k(&[(0, "ÚVODNÉ TITULKY"), (60, "Dej"), (2_500, "Záverečné titulky")], 0, Some(2_600));
        assert_eq!((x.uvod, x.zaver), (Some((0, 60 * S)), Some((2_500 * S, 2_600 * S))));
    }

    #[test]
    fn co_sa_preskakovat_nema() {
        // prvá kapitola filmu s názvom Úvod má sedemnásť minút, záver v prvej polovici nie je záver
        let x = k(&[(0, "Úvod"), (1_020, "Titulky"), (4_000, "Ráno")], 0, Some(6_000));
        assert_eq!((x.uvod, x.zaver), (None, None));
        // úvod v druhej polovici, veľmi krátky úvod, názov, v ktorom je slovo len súčasťou
        let x = k(&[(0, "Intro"), (3, "Introduction to physics"), (60, "A"), (90, "Opening")], 0, Some(100));
        assert_eq!((x.uvod, x.zaver), (None, None));
        // bez dĺžky diela
        let x = k(&[(0, "Dej"), (10, "Intro"), (60, "Credits")], 0, None);
        assert_eq!((x.uvod, x.zaver), (Some((10 * S, 60 * S)), None));
    }

    #[test]
    fn casy_su_od_zaciatku_diela() {
        // súbor sa začína v čase 10 s; kapitola pred začiatkom, vnorená kapitola a kapitola za koncom
        let x = k(&[(5, "A"), (70, ""), (70, "B"), (110, "C"), (400, "D")], 10, Some(300));
        let v: Vec<_> = x.zoznam.iter().map(|k| (k.od_ns / S, k.nazov.as_deref())).collect();
        assert_eq!(v, [(0, Some("A")), (60, Some("B")), (100, Some("C"))]);
        assert_eq!(k(&[(0, "Celý film")], 0, Some(100)), Kapitoly::default(), "jedna kapitola nič nedelí");
        assert_eq!(k(&[], 0, None), Kapitoly::default());
    }
}
