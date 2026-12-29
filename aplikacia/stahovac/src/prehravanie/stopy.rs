//! Mená stôp v ponuke prehrávača, rovnaké slová ako pri sťahovaní.

use lyra_stiahnutie::jazyky::{nazov_sk, neurceny};
use lyra_stiahnutie::pravidla::rozlozenie;
use orchidea_media::Stopa;

/// Slovenské meno jazyka; keď ho súbor neuvádza, meno stopy zo súboru.
pub fn meno_jazyka(jazyk: Option<&str>, meno: Option<&str>) -> String {
    let meno = meno.map(str::trim).filter(|m| !m.is_empty());
    match (jazyk.filter(|j| !neurceny(Some(j))), meno) {
        (Some(j), _) => nazov_sk(j).map_or_else(|| j.trim().to_lowercase(), String::from),
        (None, Some(m)) => m.into(),
        (None, None) => "Neurčený jazyk".into(),
    }
}

/// Meno a podrobnosti stopy zvuku („Slovenčina“, „5.1 · AC-3“).
pub fn meno_zvuku(s: &Stopa) -> (String, String) {
    let meno = meno_jazyka(s.jazyk.as_deref(), s.meno.as_deref());
    let kanalov = s.zvuk.map(|z| rozlozenie(z.kanalov, None)).filter(|r| !r.is_empty());
    let zdroj = s.meno.as_deref().map(str::trim).filter(|m| !m.is_empty() && *m != meno).map(String::from);
    let casti: Vec<String> = [kanalov, Some(s.kodek.meno()), zdroj].into_iter().flatten().collect();
    (meno, casti.join(" · "))
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_jadro::Zlomok;
    use orchidea_media::stopa::{Kodek, ParametreZvuku};
    use orchidea_media::zvuk::RozlozenieKanalov;

    #[test]
    fn mena() {
        let mut s = Stopa::nova(1, Kodek::Ac3, Zlomok::novy(1, 1000).unwrap());
        assert_eq!(meno_zvuku(&s), ("Neurčený jazyk".into(), "AC-3".into()));
        s.meno = Some("Komentár režiséra".into());
        assert_eq!(meno_zvuku(&s), ("Komentár režiséra".into(), "AC-3".into()));
        s.jazyk = Some("slk".into());
        let rozlozenie = RozlozenieKanalov::STEREO;
        s.zvuk = Some(ParametreZvuku { frekvencia: 48_000, kanalov: 6, rozlozenie, bitov: None });
        assert_eq!(meno_zvuku(&s), ("Slovenčina".into(), "5.1 · AC-3 · Komentár režiséra".into()));
        assert_eq!(meno_jazyka(Some("und"), Some(" ")), "Neurčený jazyk");
        assert_eq!(meno_jazyka(Some("KAZ"), None), "kaz");
    }
}
