//! **H328 – podpis balíkov aktualizácie** (mapa rizík H326, bod 4). **Pripravené, vypnuté** – zapne sa vložením
//! verejných kľúčov do [`VEREJNE_KLUCE`] a voľbou [`REZIM`] (rozhodnutie vlastníka).
//!
//! Odtlačky BLAKE3 sú v tom istom balíku ako súbory (`popis.txt`) – chránia pred poškodením. Podpis potvrdzuje
//! vydavateľa: **tajné kľúče nie sú v repozitári ani v balíku**, verejné sú zostavené do zberača.
//!
//! - **Čo sa podpisuje (H500):** dvojitý podpis ECDSA P-384 a SLH-DSA-SHA2-128s ([`dvojpodpis`], platia len oba) súboru
//!   `popis.txt` v kontexte [`KONTEXT`] – popis nesie druh, procesor, verziu, čas zostavenia a odtlačok BLAKE3 každého
//!   súboru, takže podpis popisu kryje celý balík. Kontext bráni použitiu podpisu na iný účel.
//! - **Súbor `popis.podpis`** vedľa `popis.txt` (nie je v zozname súborov popisu – zberače a krabičky, ktoré podpis
//!   neoverujú, si ho nevšímajú); tvar je v [`dvojpodpis`]. Zapíše ho `orchidea-zberac --podpis-balika`.
//! - **Kde sa overuje:** na **serveri zberača** hneď po stiahnutí vydania z GitHubu
//!   ([`crate::stahovanie`]), pred ponukou krabičkám aj zberaču na PC. Krabičky a PC berú balík len od servera
//!   kanálom šifrovaným kľúčom domácnosti. (Overenie aj v krabičke je ďalší krok.)
//! - **Prechod:** [`Rezim::Hlasi`] podpis overí a výsledok len zapíše do denníka; [`Rezim::Vyzaduje`] nepodpísaný
//!   alebo zle podpísaný balík odmietne (ostane predošlý). Viac kľúčov naraz = výmena kľúča bez výpadku.

use orchidea_kryptografia::dvojpodpis::{self, VerejneKluce};

/// Súbor podpisu v priečinku balíka.
pub const SUBOR: &str = "popis.podpis";
/// Kontext dvojitého podpisu (podpis kanála používateľa ani programov pre Windows tu neplatí).
pub const KONTEXT: &str = dvojpodpis::KONTEXT_BALIK;

/// Čo zberač robí s podpisom balíka.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // prepínač: „hlási“ a „vyžaduje“ zapne vlastník spolu s verejnými kľúčmi
pub enum Rezim {
    /// Podpis sa neoveruje (správanie pred H328).
    Vypnuty,
    /// Podpis sa overí a výsledok ide do denníka; balík sa prijme aj bez platného podpisu.
    Hlasi,
    /// Balík bez platného podpisu sa odmietne.
    Vyzaduje,
}

/// **Prepínač podpisu.** Bez kľúčov v [`VEREJNE_KLUCE`] platí vždy [`Rezim::Vypnuty`].
pub const REZIM: Rezim = Rezim::Vypnuty;

/// Verejné kľúče vydavateľa (dvojice P-384 a SLH-DSA šestnástkovo). Platí podpis ktoroukoľvek **celou** dvojicou.
/// **Prázdne = podpis vypnutý.**
pub const VEREJNE_KLUCE: &[VerejneKluce<'static>] = &[];

// Skúšobné kľúče do programu nesmú.
const _: () = {
    let mut i = 0;
    while i < VEREJNE_KLUCE.len() {
        assert!(!dvojpodpis::su_skusobne(&VEREJNE_KLUCE[i]), "verejný skúšobný kľúč nesmie byť v programe");
        i += 1;
    }
};

/// Platný režim pre dané kľúče (bez kľúčov vypnutý).
pub fn rezim(rezim: Rezim, kluce: &[VerejneKluce<'_>]) -> Rezim {
    if kluce.is_empty() { Rezim::Vypnuty } else { rezim }
}

/// Overí podpis `podpis` (text súboru `popis.podpis`) popisu `popis` niektorou z dvojíc `kluce`. Chyba je z poslednej
/// skúšanej dvojice.
pub fn over(popis: &[u8], podpis: &str, kluce: &[VerejneKluce<'_>]) -> Result<(), String> {
    let mut chyba = dvojpodpis::Chyba::BezKlucov;
    for k in kluce {
        match dvojpodpis::over(k, KONTEXT, popis, podpis) {
            Ok(()) => return Ok(()),
            Err(e) => chyba = e,
        }
    }
    Err(chyba.to_string())
}

/// Posúdi balík pri režime `rezim`: `Ok(None)` = neoveruje sa; `Ok(Some(riadok))` = prijatý, riadok do denníka;
/// `Err` = odmietnutý. `podpis` = text súboru `popis.podpis`, ak v balíku je.
pub fn posud(
    rezim: Rezim,
    kluce: &[VerejneKluce<'_>],
    popis: &[u8],
    podpis: Option<&str>,
) -> Result<Option<String>, String> {
    let rezim = self::rezim(rezim, kluce);
    if rezim == Rezim::Vypnuty {
        return Ok(None);
    }
    let vysledok = match podpis {
        Some(p) => over(popis, p, kluce),
        None => Err(format!("balík nemá podpis ({SUBOR})")),
    };
    match (vysledok, rezim) {
        (Ok(()), _) => Ok(Some("podpis vydavateľa ✓ (ECDSA P-384 a SLH-DSA, H500)".into())),
        (Err(e), Rezim::Vyzaduje) => Err(format!("podpis vydavateľa ✗ – {e} (H328)")),
        (Err(e), _) => {
            Ok(Some(format!("podpis vydavateľa ✗ – {e}; balík prijatý, podpis sa zatiaľ len hlási (H328)")))
        }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{NAHODA_KLUCOV_B, SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};

    const POPIS: &str = "# ORCHIDEA – balík aktualizácie (R264)\ndruh=klic\narch=aarch64\nverzia=abc1234\n\
                         cas=1797600000\nsubor=init 3 6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85\n";

    /// Podpis verejným skúšobným kľúčom (raz pre všetky skúšky).
    fn podpis() -> &'static str {
        static P: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        P.get_or_init(|| {
            TajneKluce::z_nahody(&SKUSOBNE_SEMENO).podpis(KONTEXT, POPIS.as_bytes(), &[0; 16]).unwrap()
        })
    }

    #[test]
    fn podpis_sedi_a_zmena_nie() {
        let k = [SKUSOBNE_KLUCE];
        assert_eq!(over(POPIS.as_bytes(), podpis(), &k), Ok(()));
        for iny in [POPIS.replace("6437b3", "6437b4"), POPIS.replace("abc1234", "abc1235")] {
            assert!(over(iny.as_bytes(), podpis(), &k).unwrap_err().contains("nesedí"));
        }
        // podpis toho istého textu pre kanál používateľa tu neplatí
        let t = TajneKluce::z_nahody(&SKUSOBNE_SEMENO);
        let kanal = t.podpis(dvojpodpis::KONTEXT_KANAL, POPIS.as_bytes(), &[0; 16]).unwrap();
        assert!(over(POPIS.as_bytes(), &kanal, &k).is_err());
        // starý jednoduchý podpis nemá tvar
        let stary = "alg=ecdsa-p256-sha256\npodpis=00\n";
        assert!(over(POPIS.as_bytes(), stary, &k).unwrap_err().contains("súbor podpisu"));
        // výmena kľúča: stačí jedna celá dvojica; dvojica zložená z dvoch vydavateľov nie
        let (p2, s2) = TajneKluce::z_nahody(&[3; NAHODA_KLUCOV_B]).verejne();
        let druhy = VerejneKluce { p384: &p2, slhdsa: &s2 };
        assert_eq!(over(POPIS.as_bytes(), podpis(), &[druhy, SKUSOBNE_KLUCE]), Ok(()));
        let zmes =
            [VerejneKluce { p384: &p2, ..SKUSOBNE_KLUCE }, VerejneKluce { slhdsa: &s2, ..SKUSOBNE_KLUCE }];
        assert!(over(POPIS.as_bytes(), podpis(), &zmes).is_err());
        assert!(over(POPIS.as_bytes(), podpis(), &[]).is_err());
    }

    #[test]
    fn rezimy_prechodu() {
        let p = POPIS.as_bytes();
        let k = [SKUSOBNE_KLUCE];
        // bez kľúča je podpis vždy vypnutý – aj keby bol režim „vyžaduje“ (dnešný stav)
        assert_eq!(posud(Rezim::Vyzaduje, &[], p, None), Ok(None));
        assert_eq!(posud(REZIM, VEREJNE_KLUCE, p, None), Ok(None));
        assert_eq!(posud(Rezim::Vypnuty, &k, p, Some("čokoľvek")), Ok(None));
        // hlási: prijme aj nepodpísaný, s riadkom
        assert!(posud(Rezim::Hlasi, &k, p, None).unwrap().unwrap().contains("✗"));
        assert!(posud(Rezim::Hlasi, &k, p, Some(podpis())).unwrap().unwrap().contains("✓"));
        // vyžaduje: nepodpísaný alebo zle podpísaný odmietne
        assert!(posud(Rezim::Vyzaduje, &k, p, None).unwrap_err().contains("nemá podpis"));
        assert!(posud(Rezim::Vyzaduje, &k, b"iny popis", Some(podpis())).is_err());
        assert!(posud(Rezim::Vyzaduje, &k, p, Some(podpis())).unwrap().unwrap().contains("✓"));
    }
}
