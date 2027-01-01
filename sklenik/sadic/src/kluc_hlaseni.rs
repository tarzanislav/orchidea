//! **H499 – kľúč hlásení pri zápise karty.** Krabička u používateľa posiela hlásenia šifrované vlastným kľúčom, ktorý
//! pozná len ona a počítač vlastníka ([`sklenik_korene::hlasenia::kluc`]). Zapisovač ho pripraví sám, človek nekliká
//! nič navyše:
//!
//! | karta | čo sa stane |
//! |---|---|
//! | „Zachovať nastavenia“ a na karte kľúč je | ostane na karte a prevezme sa aj na počítač |
//! | karta pre používateľa bez kľúča | nový kľúč: najprv chránene na počítač, potom na kartu |
//! | počítač bez zberača meraní (cudzí) | nový nevznikne – krabička si ho vytvorí sama, keď človek hlásenia zapne |
//! | iná karta bez kľúča | nič |
//!
//! **H501 – hlavná cesta hlásení:** karta pre používateľa dostane aj adresu a tému vlastného relé z `KLUCE\rele.txt`
//! ([`rele_na_kartu`]), aj do zachovaného `SKLENIK.TXT`. Bez toho súboru sa na karte nič nemení a Zapisovač to povie
//! (H503).
//!
//! Na počítači je kľúč v `KLUCE\krabicky` vedľa priečinka meraní, z ktorého číta zberač, a v zálohe karty – oboje
//! chránené Windows ([`sklenik_korene::hlasenia::kluce_pc`]). Kľúč sa nikde nevypíše.

use sklenik_karta::ReleHlaseni;
use sklenik_korene::hlasenia::KlucKrabicky;
use sklenik_korene::hlasenia::kluc::{CESTA_NA_KARTE, NAHODA_B, vymaz_text};
use sklenik_korene::hlasenia::{kluce_pc, rele};
use std::path::{Path, PathBuf};

/// Kľúč na starej karte.
#[derive(Debug, Clone, Default)]
pub enum NaStarejKarte {
    #[default]
    Nie,
    Je(KlucKrabicky),
    /// súbor je, ale neplatí
    Poskodeny,
}

/// Čo sa zapíše na novú kartu a čo sa o tom povie.
#[derive(Debug, Default)]
pub struct NaKartu {
    kluc: Option<KlucKrabicky>,
    veta: Option<String>,
}

/// Je to súbor s kľúčom hlásení na 2. oddiele?
pub fn je_kluc(cesta: &str) -> bool {
    cesta.eq_ignore_ascii_case(CESTA_NA_KARTE)
}

/// Priečinok kľúčov krabičiek na tomto počítači – podľa nastavenia zberača (`priecinok=` v `zberac.txt`), aby kľúč
/// bol tam, kde ho zberač hľadá. `None` = zberač tu nie je.
pub fn priecinok_na_pc() -> Option<PathBuf> {
    let t = sklenik_korene::zber::priecinok_nastavenia()?.join("zberac.txt");
    let merania = crate::pribalenie::priecinok_z_nastavenia_zberaca(&std::fs::read_to_string(t).ok()?)?;
    kluce_pc::priecinok(&merania).filter(|_| merania.is_dir())
}

/// Pripraví kľúč pre zapisovanú kartu (tabuľka v opise modulu). `pouzivatel` – karta bude mať `rezim=pouzivatel`;
/// `na_pc` – [`priecinok_na_pc`]; `nahoda` – systémový generátor.
pub fn priprav(
    pouzivatel: bool,
    stary: &NaStarejKarte,
    na_pc: Option<&Path>,
    nahoda: impl FnOnce() -> Option<[u8; NAHODA_B]>,
) -> NaKartu {
    if let NaStarejKarte::Je(k) = stary {
        let p = k.pseudonym();
        let veta = match na_pc.map(|d| kluce_pc::uloz(d, k)) {
            Some(Ok(_)) => format!("kľúč hlásení krabičky {p}: ostal na karte, je aj na tomto počítači"),
            Some(Err(e)) => {
                format!("kľúč hlásení krabičky {p}: ostal na karte, na počítač sa neuložil – {e}")
            }
            None => {
                format!("kľúč hlásení krabičky {p}: ostal na karte (zberač meraní na tomto počítači nie je)")
            }
        };
        return NaKartu { kluc: Some(k.clone()), veta: Some(veta) };
    }
    if !pouzivatel {
        return NaKartu::default();
    }
    let poskodeny = matches!(stary, NaStarejKarte::Poskodeny);
    let Some(d) = na_pc else {
        // celé vety – skúška textov ich hľadá v zdroji
        let veta = if poskodeny {
            "kľúč hlásení na starej karte bol poškodený: krabička si vytvorí vlastný, keď na nej niekto zapne hlásenia"
        } else {
            "kľúč hlásení: krabička si vytvorí vlastný, keď na nej niekto zapne hlásenia"
        };
        return NaKartu { kluc: None, veta: Some(veta.into()) };
    };
    let novy = nahoda().ok_or_else(|| "systém nedal náhodné bajty".to_string()).and_then(|mut n| {
        let k = KlucKrabicky::novy(&n).map_err(|e| e.to_string());
        vymaz_text(&mut n);
        let k = k?;
        kluce_pc::uloz(d, &k).map(|_| k)
    });
    match novy {
        Ok(k) => {
            let p = k.pseudonym();
            let veta = if poskodeny {
                format!(
                    "kľúč hlásení krabičky {p}: nový (na starej karte bol poškodený), na karte aj na tomto počítači"
                )
            } else {
                format!("kľúč hlásení krabičky {p}: nový, na karte aj na tomto počítači")
            };
            NaKartu { kluc: Some(k), veta: Some(veta) }
        }
        Err(e) => NaKartu {
            kluc: None,
            veta: Some(format!("kľúč hlásení sa nepripravil ({e}) – krabička si vytvorí vlastný")),
        },
    }
}

/// **H501:** relé hlásení pre kartu z `KLUCE\rele.txt` (`na_pc` – [`priecinok_na_pc`]). `Ok(None)` = súbor alebo zberač na
/// počítači nie je – karta ostane bez zmeny.
pub fn rele_na_kartu(
    na_pc: Option<&Path>,
    nahoda: impl FnOnce() -> Option<[u8; rele::NAHODA_TEMY_B]>,
) -> Result<Option<ReleHlaseni>, String> {
    let Some(kluce) = na_pc.and_then(rele::priecinok_klucov) else { return Ok(None) };
    Ok(rele::nastavenie(kluce, nahoda)?.and_then(|r| ReleHlaseni::nove(r.adresa(), r.tema())))
}

/// Veta o relé do okna a výstupu (bez adresy); `pouzivatel` – karta bude mať `rezim=pouzivatel`; `zberac` – na počítači
/// je zberač ([`priecinok_na_pc`]), takže `rele.txt` má v `KLUCE` byť.
pub fn veta_rele(
    pouzivatel: bool,
    zberac: bool,
    rele: &Result<Option<ReleHlaseni>, String>,
) -> Option<String> {
    match rele {
        _ if !pouzivatel => None,
        Ok(None) => zberac.then(|| {
            "hlavnú cestu hlásení (relé) som na kartu nedoplnil – v priečinku KLUCE chýba rele.txt".into()
        }),
        Ok(Some(_)) => Some("hlavná cesta hlásení (relé) je na karte nastavená".into()),
        Err(e) => Some(format!("hlavná cesta hlásení (relé) nie je nastavená – {e}")),
    }
}

/// Bude mať karta po zápise `rezim=pouzivatel`? `aj_sklenik` – `SKLENIK.TXT` sa vráti zo zálohy, takže rozhoduje on;
/// inak `pouzivatel` z nového nastavenia.
pub fn bude_pouzivatel(zaloha: Option<&crate::zachovaj::Zaloha>, aj_sklenik: bool, pouzivatel: bool) -> bool {
    let vrateny = zaloha.filter(|_| aj_sklenik).and_then(|z| z.prvy("SKLENIK.TXT"));
    vrateny.map_or(pouzivatel, |t| sklenik_karta::rezim_pouzivatela_v_texte(&String::from_utf8_lossy(t)))
}

/// [`priprav`] pre zápis so zálohou starej karty (`pouzivatel` – [`bude_pouzivatel`]).
pub fn pre_zapis(
    zaloha: Option<&crate::zachovaj::Zaloha>,
    pouzivatel: bool,
    na_pc: Option<&Path>,
    nahoda: impl FnOnce() -> Option<[u8; NAHODA_B]>,
) -> NaKartu {
    priprav(pouzivatel, zaloha.map_or(&NaStarejKarte::Nie, |z| &z.kluc), na_pc, nahoda)
}

impl NaKartu {
    /// Súbor na 2. oddiel karty (cesta, obsah – tajný).
    pub fn subor(&self) -> Option<crate::zip::SuborZPamate> {
        self.kluc.as_ref().map(|k| (CESTA_NA_KARTE.to_string(), k.do_textu()))
    }

    /// Veta do okna a výstupu; `zapisane` = súbory z pamäte sú na 2. oddiele. Bez obsahu kľúča.
    pub fn veta(&self, zapisane: bool) -> Option<String> {
        if self.kluc.is_some() && !zapisane {
            return Some("kľúč hlásení sa na kartu nezapísal".into());
        }
        self.veta.clone()
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn nahoda(i: u8) -> [u8; NAHODA_B] {
        std::array::from_fn(|j| (j as u8).wrapping_mul(61).wrapping_add(i) ^ 0x2d)
    }

    /// **H501:** relé pre kartu z `rele.txt` – bez súboru nič, zlý súbor povie dôvod bez obsahu; vety majú preklad.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h501_rele_na_kartu() {
        let d = std::env::temp_dir().join(format!("sadic-h501-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pc = kluce_pc::priecinok(&d.join("ZBER_MERANI")).unwrap();
        let kluce = rele::priecinok_klucov(&pc).unwrap();
        std::fs::create_dir_all(kluce).unwrap();
        let nahoda = || Some([5u8; rele::NAHODA_TEMY_B]);
        let preklad = |v: &str| crate::texty::preloz(crate::texty::Jazyk::En, v);
        assert_eq!(rele_na_kartu(None, nahoda), Ok(None));
        let r = rele_na_kartu(Some(&pc), nahoda);
        assert!(
            r == Ok(None) && veta_rele(true, false, &r).is_none() && veta_rele(false, true, &r).is_none()
        );
        let bez = veta_rele(true, true, &r).unwrap();
        assert!(bez.contains("chýba rele.txt") && preklad(&bez) != bez);
        std::fs::write(kluce.join(rele::SUBOR_RELE), "adresa=https://rele.example.org\n").unwrap();
        let r = rele_na_kartu(Some(&pc), nahoda);
        let na_kartu = r.clone().unwrap().unwrap();
        assert_eq!((na_kartu.adresa(), na_kartu.tema().len()), ("https://rele.example.org", 40));
        // KORENE a karta majú to isté pravidlo pre adresu
        for a in [
            "https://a.b",
            "https://ntfy.sh",
            "http://a.b",
            "https://a.b/",
            "https://A.b",
            "https://a.b:1",
            "",
        ] {
            assert_eq!(rele::platna_adresa(a), sklenik_karta::platna_adresa_rele(a), "{a}");
        }
        std::fs::write(kluce.join(rele::SUBOR_RELE), "adresa=http://zla.example\n").unwrap();
        let zle = rele_na_kartu(Some(&pc), nahoda);
        for r in [&r, &zle] {
            let v = veta_rele(true, true, r).unwrap();
            assert!(!v.contains("example"), "{v}");
            assert_ne!(preklad(&v), v);
            assert!(veta_rele(false, true, r).is_none());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// **H499:** kedy kľúč vznikne, ostane alebo nevznikne; na počítači je skôr ako na karte; veta kľúč neobsahuje.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok (std::env::temp_dir)")]
    fn h499_kluc_pri_zapise() {
        let d = std::env::temp_dir().join(format!("sadic-h499-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let pc = kluce_pc::priecinok(&d.join("ZBER_MERANI")).unwrap();
        // každá veta má preklad
        let veta_s_prekladom = |n: &NaKartu, zapisane: bool| {
            let v = n.veta(zapisane).unwrap();
            for j in [crate::texty::Jazyk::Cs, crate::texty::Jazyk::En] {
                assert_ne!(crate::texty::preloz(j, &v), v);
            }
            v
        };
        let ziadna = || -> Option<[u8; NAHODA_B]> { panic!("nový kľúč nemá vzniknúť") };
        // nová karta pre používateľa
        let n = priprav(true, &NaStarejKarte::Nie, Some(&pc), || Some(nahoda(1)));
        let (cesta, obsah) = n.subor().unwrap();
        assert!(je_kluc(&cesta) && je_kluc("orchidea/hlasenia/kluc.txt") && !je_kluc("ORCHIDEA/HLASENIA/X"));
        let k = KlucKrabicky::z_textu(&obsah).unwrap();
        assert!(kluce_pc::nacitaj(&pc, k.pseudonym()).unwrap().unwrap().rovnaky(&k));
        let veta = veta_s_prekladom(&n, true);
        assert!(veta.contains(k.pseudonym()) && veta.contains("nový"), "{veta}");
        assert!(veta_s_prekladom(&n, false).contains("nezapísal"));
        // zachovaná karta – ten istý kľúč, aj na počítač (aj karta vlastníka)
        let stary = KlucKrabicky::novy(&nahoda(2)).unwrap();
        for pouzivatel in [true, false] {
            let n = priprav(pouzivatel, &NaStarejKarte::Je(stary.clone()), Some(&pc), ziadna);
            assert!(KlucKrabicky::z_textu(&n.subor().unwrap().1).unwrap().rovnaky(&stary));
            assert!(kluce_pc::nacitaj(&pc, stary.pseudonym()).unwrap().is_some());
            assert!(veta_s_prekladom(&n, true).contains("ostal na karte, je aj"));
        }
        // cudzí počítač – kľúč karty ostane, nový nevznikne
        let n = priprav(true, &NaStarejKarte::Je(stary), None, ziadna);
        assert!(n.subor().is_some() && veta_s_prekladom(&n, true).contains("nie je"));
        for s in [NaStarejKarte::Nie, NaStarejKarte::Poskodeny] {
            let n = priprav(true, &s, None, ziadna);
            assert!(n.subor().is_none() && veta_s_prekladom(&n, true).contains("vytvorí vlastný"));
        }
        // karta vlastníka bez kľúča – nič; poškodený kľúč – nový, povie to
        let n = priprav(false, &NaStarejKarte::Nie, Some(&pc), ziadna);
        assert!(n.subor().is_none() && n.veta(true).is_none());
        let n = priprav(true, &NaStarejKarte::Poskodeny, Some(&pc), || Some(nahoda(3)));
        assert!(n.subor().is_some() && veta_s_prekladom(&n, true).contains("poškodený"));
        // bez náhody alebo bez uloženia na počítač kľúč na kartu nejde
        assert!(priprav(true, &NaStarejKarte::Nie, Some(&pc), || None).subor().is_none());
        let subor = d.join("subor");
        std::fs::write(&subor, "x").unwrap();
        let n = priprav(true, &NaStarejKarte::Nie, Some(&subor.join("krabicky")), || Some(nahoda(4)));
        assert!(n.subor().is_none() && veta_s_prekladom(&n, true).contains("nepripravil"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
