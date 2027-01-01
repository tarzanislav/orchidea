//! **H508 – podpis obrazu karty** (vydania `obraz-skusobny` a `obraz-RRRR-MM-DD-<verzia>`). Overuje ho zberač na PC po
//! stiahnutí a Zapisovač pred zápisom na kartu.
//!
//! Podpisuje sa **výťah z `popis-obrazu.txt`** ([`podpisany_text`]): riadky [`POLIA`] v pevnom poradí – druh, verzia,
//! commit, čas a veľkosť s odtlačkom SHA-256 zipu aj obrazu. Ostatné riadky (`kanal=`, `beh=`, `overene=`, `stiahnute=`)
//! podpis nekryje, preto ten istý podpis platí pre skúšobné vydanie, pre stabilné (pridá `overene=`) aj pre kópiu na PC.
//! Kontext [`KONTEXT`] je vlastný – podpis balíka tu neplatí a naopak. Kľúče sú [`crate::kanal::VEREJNY_KLUC`].

use orchidea_kryptografia::dvojpodpis::{self, VerejneKluce};

/// Kontext dvojitého podpisu obrazu karty.
pub const KONTEXT: &str = dvojpodpis::KONTEXT_OBRAZ;
/// Popis a podpis obrazu vo vydaní na GitHube.
pub const VO_VYDANI: [&str; 2] = ["popis-obrazu.txt", "popis-obrazu.podpis"];
/// Popis a podpis obrazu v priečinku `OBRAZY` na PC (ukladá ich zberač).
pub const NA_PC: [&str; 2] = ["popis.txt", "popis.podpis"];
/// Podpísané riadky popisu – každý práve raz.
pub const POLIA: [&str; 6] = ["druh", "verzia", "commit", "cas_commitu", "subor", "obraz"];
/// Veta o chýbajúcom podpise.
pub const CHYBA_BEZ_PODPISU: &str = "obraz nemá podpis vydavateľa";

/// Súbor z popisu: meno, veľkosť a SHA-256 (malé číslice).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subor {
    pub meno: String,
    pub velkost: u64,
    pub sha256: String,
}

impl Subor {
    fn z_textu(t: &str) -> Option<Subor> {
        let p: Vec<&str> = t.split(' ').collect();
        let [meno, velkost, sha] = p[..] else { return None };
        let sha = sha.strip_prefix("sha256:")?;
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (!meno.is_empty() && sha.len() == 64 && sha.bytes().all(hex)).then_some(())?;
        Some(Subor { meno: meno.into(), velkost: velkost.parse().ok()?, sha256: sha.into() })
    }
}

/// Podpísané údaje obrazu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obraz {
    pub verzia: String,
    pub commit: String,
    /// súbor vydania (zip)
    pub subor: Subor,
    /// obraz v zipe (`obraz/sklenik-rpi.img`)
    pub obraz: Subor,
}

/// Presné bajty, ktoré sa podpisujú: riadky [`POLIA`] v tomto poradí. Chýbajúci alebo dvojitý riadok je chyba – každý, kto
/// popis číta, tak vidí tú istú hodnotu, akú kryje podpis.
pub fn podpisany_text(popis: &str) -> Result<String, String> {
    let mut von = String::new();
    for k in POLIA {
        let mut h = popis.lines().filter_map(|r| r.trim_end_matches('\r').strip_prefix(k)?.strip_prefix('='));
        match (h.next(), h.next()) {
            (Some(h), None) => von += &format!("{k}={h}\n"),
            (None, _) => return Err(format!("popis obrazu: chýba riadok {k}=")),
            _ => return Err(format!("popis obrazu: riadok {k}= je dvakrát")),
        }
    }
    Ok(von)
}

/// Podpísané údaje z popisu (podpis neoveruje).
pub fn rozober(popis: &str) -> Result<Obraz, String> {
    let t = podpisany_text(popis)?;
    let pole = |k: &str| t.lines().find_map(|r| r.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
    let subor = |k: &str| Subor::z_textu(pole(k)).ok_or_else(|| format!("popis obrazu: zlý riadok {k}="));
    Ok(Obraz {
        verzia: pole("verzia").into(),
        commit: pole("commit").into(),
        subor: subor("subor")?,
        obraz: subor("obraz")?,
    })
}

/// Overí podpis popisu obrazu a vráti podpísané údaje.
pub fn over(popis: &[u8], podpis: &[u8], kluce: &VerejneKluce<'_>) -> Result<Obraz, String> {
    let popis = std::str::from_utf8(popis).map_err(|_| "popis obrazu nie je text".to_string())?;
    let podpis = std::str::from_utf8(podpis).map_err(|_| "podpis vydavateľa nie je text".to_string())?;
    dvojpodpis::over(kluce, KONTEXT, podpisany_text(popis)?.as_bytes(), podpis)
        .map_err(|e| format!("podpis vydavateľa neplatí – {e}"))?;
    rozober(popis)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};

    fn popis() -> String {
        format!(
            "druh=A-OFICIALNY-S3\nkanal=skusobny\nverzia=c2dd89c\ncommit=c2dd89c000\n\
             cas_commitu=2026-12-16T06:25:13Z\nbeh=https://example.invalid/1\n\
             subor=sklenik-rpi.zip 3 sha256:{}\nobraz=obraz/sklenik-rpi.img 9 sha256:{}\n",
            "a".repeat(64),
            "b".repeat(64)
        )
    }

    /// Jeden podpis platí pre skúšobné vydanie, stabilné aj kópiu na PC; zmena podpísaného riadku, dvojitý riadok a iný
    /// účel nie.
    #[test]
    fn h508_podpis_vytahu_popisu() {
        let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        let text = podpisany_text(&popis()).unwrap();
        assert_eq!(text.lines().count(), POLIA.len());
        let p = t.podpis(KONTEXT, text.as_bytes(), &[0; 16]).unwrap();
        let over = |popis: &str, podpis: &str| over(popis.as_bytes(), podpis.as_bytes(), &SKUSOBNE_KLUCE);
        let o = over(&popis(), &p).unwrap();
        assert_eq!((o.verzia.as_str(), o.subor.velkost, o.obraz.velkost), ("c2dd89c", 3, 9));
        let stabilny = popis().replace("kanal=skusobny", "kanal=stabilny") + "overene=02\nstiahnute=dnes\n";
        assert_eq!(over(&stabilny, &p), Ok(o.clone()));
        assert_eq!(over(&popis().replace('\n', "\r\n"), &p), Ok(o));
        for (co, na) in [
            ("c2dd89c\n", "c2dd89d\n"),
            ("06:25:13", "06:25:14"),
            (".zip 3", ".zip 4"),
            ("aaaa", "aaab"),
            ("bbbb", "bbba"),
            ("druh=A", "druh=B"),
        ] {
            assert!(over(&popis().replacen(co, na, 1), &p).is_err(), "{co}");
        }
        for zly in [popis() + "subor=iny.zip 3 sha256:00\n", popis().replace("obraz=", "obrazok=")] {
            assert!(over(&zly, &p).unwrap_err().contains("popis obrazu"));
        }
        // podpis toho istého textu ako balíka neplatí
        let balik = t.podpis(crate::podpis_balika::KONTEXT, text.as_bytes(), &[0; 16]).unwrap();
        assert!(over(&popis(), &balik).unwrap_err().contains("neplatí"));
        assert!(super::over(popis().as_bytes(), p.as_bytes(), crate::kanal::VEREJNY_KLUC).is_err());
    }
}
