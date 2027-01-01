//! **H508 – podpis vydavateľa pri obraze karty** ([`sklenik_korene::podpis_obrazu`]). Zapisovač ho hľadá vedľa vybraného
//! súboru: `popis.txt` a `popis.podpis` (priečinok `OBRAZY`, ukladá ich zberač) alebo `popis-obrazu.txt`
//! a `popis-obrazu.podpis` (vydanie stiahnuté ručne).
//!
//! - **Pred zápisom** ([`over`]): podpis a SHA-256 toho súboru, z ktorého sa naozaj zapisuje (pri zipe po rozbalení).
//!   Neplatný podpis alebo iný obsah = nič sa nezapíše. Chýbajúci podpis je len upozornenie – obraz vybral človek.
//! - **V otázke pred zápisom** ([`rychlo`]): podpis a mená bez čítania celého obrazu.
//! - Obraz upravený na tomto PC („Pre používateľa“, „so S2“, „bez S2“) podpis nemá – jeho obsah je iný. Overí sa preto
//!   pôvodný súbor pri príprave.

use orchidea_kryptografia::dvojpodpis::VerejneKluce;
use sklenik_korene::podpis_obrazu::{self, NA_PC, Obraz, VO_VYDANI};
use std::io::Read;
use std::path::Path;

/// Čo sa o podpise obrazu vie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Podpis {
    /// podpis platí pre verziu (krátky odtlačok commitu)
    Platny(String),
    /// podpis vedľa súboru nie je, alebo popis patrí inému súboru
    Chyba,
    /// podpis neplatí alebo obsah nesedí s podpísaným popisom – dôvod
    Neplatny(String),
}

impl Podpis {
    /// Riadok do výstupu a správ jadra (slovensky; okno má texty v katalógu – [`Podpis::kluc_textu`]).
    pub fn riadok(&self) -> String {
        let (k, p) = self.kluc_textu();
        crate::texty::text_s(crate::texty::Jazyk::Sk, k, &[("co", p)])
    }

    /// Veta do okna a výstupu: (kľúč katalógu textov, parameter).
    pub fn kluc_textu(&self) -> (&'static str, &str) {
        match self {
            Podpis::Platny(v) => ("okno.podpis.platny", v),
            Podpis::Chyba => ("okno.podpis.chyba", ""),
            Podpis::Neplatny(e) => ("okno.podpis.neplatny", e),
        }
    }
}

/// Podpísaný popis vedľa súboru `vybrany`, ktorý hovorí práve o ňom (podľa mena zipu alebo obrazu).
fn popis_suboru(vybrany: &Path, kluce: &VerejneKluce<'_>) -> Result<Option<Obraz>, String> {
    let (Some(d), Some(meno)) = (vybrany.parent(), vybrany.file_name()) else { return Ok(None) };
    let meno = meno.to_string_lossy();
    for [popis, podpis] in [NA_PC, VO_VYDANI] {
        let Ok(popis) = std::fs::read(d.join(popis)) else { continue };
        let patri =
            std::str::from_utf8(&popis).ok().and_then(|t| podpis_obrazu::rozober(t).ok()).is_some_and(|o| {
                [&o.subor.meno, &o.obraz.meno]
                    .iter()
                    .any(|m| m.rsplit('/').next().is_some_and(|m| m.eq_ignore_ascii_case(&meno)))
            });
        // popis iného súboru alebo popis bez podpisu: o vybranom súbore nehovorí nič
        let (true, Ok(podpis)) = (patri, std::fs::read(d.join(podpis))) else { continue };
        return podpis_obrazu::over(&popis, &podpis, kluce).map(Some);
    }
    Ok(None)
}

/// Podpis vedľa súboru `vybrany` bez čítania obrazu (obsah sa overí pri zápise – [`over`]).
#[allow(dead_code)] // volá len okno Zapisovača (Windows), nie Zápis obrazu
pub fn rychlo(vybrany: &Path, kluce: &VerejneKluce<'_>) -> Podpis {
    match popis_suboru(vybrany, kluce) {
        Ok(Some(o)) => Podpis::Platny(o.verzia),
        Ok(None) => Podpis::Chyba,
        Err(e) => Podpis::Neplatny(e),
    }
}

/// Podpis súboru `vybrany` aj s obsahom: `obraz` je rozbalený obraz disku, z ktorého sa zapisuje (bez zipu ten istý
/// súbor). `priebeh` dostane (prečítané, spolu).
pub fn over(
    vybrany: &Path,
    obraz: &mut dyn Read,
    velkost: u64,
    kluce: &VerejneKluce<'_>,
    priebeh: &mut dyn FnMut(u64, u64),
) -> std::io::Result<Podpis> {
    let o = match popis_suboru(vybrany, kluce) {
        Ok(Some(o)) => o,
        Ok(None) => return Ok(Podpis::Chyba),
        Err(e) => return Ok(Podpis::Neplatny(e)),
    };
    let nesedi = || Podpis::Neplatny("obsah obrazu nesedí s podpísaným popisom".into());
    if velkost != o.obraz.velkost {
        return Ok(nesedi());
    }
    let mut h = crate::sha256::Sha256::novy();
    let (mut buf, mut hotovo) = (vec![0u8; 1 << 20], 0u64);
    loop {
        let n = obraz.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.pridaj(&buf[..n]);
        hotovo += n as u64;
        priebeh(hotovo, velkost);
    }
    Ok(if crate::sha256::hex(&h.dokonci()) == o.obraz.sha256 { Podpis::Platny(o.verzia) } else { nesedi() })
}

/// [`over`] pre obraz v súbore `obraz`, kľúčmi v programe; neplatný podpis je chyba (nič sa nezapíše ani nepripraví).
pub fn over_subor(vybrany: &Path, obraz: &Path, priebeh: &mut dyn FnMut(u64, u64)) -> Result<Podpis, String> {
    let mut f = std::fs::File::open(obraz).map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))?;
    let n = f.metadata().map_err(|e| format!("obraz sa nedá otvoriť ({:?})", e.kind()))?.len();
    match over(vybrany, &mut f, n, sklenik_korene::kanal::VEREJNY_KLUC, priebeh) {
        Ok(Podpis::Neplatny(e)) => Err(format!("podpis vydavateľa: neplatný – obraz sa nepoužil ({e})")),
        Ok(p) => Ok(p),
        Err(e) => Err(format!("obraz sa nedá prečítať ({:?})", e.kind())),
    }
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::dvojpodpis::{SKUSOBNE_KLUCE, SKUSOBNE_SEMENO, TajneKluce};
    use std::path::PathBuf;

    fn docasny(meno: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("orchidea-h508-{meno}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sha(d: &[u8]) -> String {
        crate::sha256::hex(&crate::sha256::Sha256::novy().pridaj(d).dokonci())
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h508_podpis_vedla_obrazu() {
        let d = docasny("sadic");
        let (zip, img) = (b"PK zip".as_slice(), b"OBRAZ DISKU".as_slice());
        let popis = format!(
            "druh=A-OFICIALNY-S3\nkanal=skusobny\nverzia=c2dd89c\ncommit=c2dd89c0\ncas_commitu=2026-12-16T06:25:13Z\n\
             subor=sklenik-rpi.zip {} sha256:{}\nobraz=obraz/sklenik-rpi.img {} sha256:{}\n",
            zip.len(),
            sha(zip),
            img.len(),
            sha(img)
        );
        let text = podpis_obrazu::podpisany_text(&popis).unwrap();
        let podpis = TajneKluce::z_nahody(&SKUSOBNE_SEMENO)
            .podpis(podpis_obrazu::KONTEXT, text.as_bytes(), &[0; 16])
            .unwrap();
        let cesta = d.join("sklenik-rpi.zip");
        let skus = |vybrany: &Path, obsah: &[u8]| {
            over(vybrany, &mut &obsah[..], obsah.len() as u64, &SKUSOBNE_KLUCE, &mut |_, _| {}).unwrap()
        };
        let platny = Podpis::Platny("c2dd89c".into());
        // nič vedľa; potom popis bez podpisu
        assert_eq!((rychlo(&cesta, &SKUSOBNE_KLUCE), skus(&cesta, img)), (Podpis::Chyba, Podpis::Chyba));
        for [meno_popisu, meno_podpisu] in [NA_PC, VO_VYDANI] {
            std::fs::write(d.join(meno_popisu), format!("{popis}stiahnute=dnes\n")).unwrap();
            assert_eq!(rychlo(&cesta, &SKUSOBNE_KLUCE), Podpis::Chyba);
            std::fs::write(d.join(meno_podpisu), &podpis).unwrap();
            // zip aj samotný obraz; iný súbor v tom istom priečinku podpis nemá
            for m in ["sklenik-rpi.zip", "SKLENIK-RPI.ZIP", "sklenik-rpi.img"] {
                assert_eq!(rychlo(&d.join(m), &SKUSOBNE_KLUCE), platny, "{m}");
                assert_eq!(skus(&d.join(m), img), platny, "{m}");
            }
            for m in ["moj.img", "sklenik-rpi-pouzivatel.img"] {
                assert_eq!(skus(&d.join(m), img), Podpis::Chyba, "{m}");
            }
            // zmenený obraz rovnakej aj inej dĺžky
            for zly in [b"OBRAZ DISKX".as_slice(), b"OBRAZ".as_slice()] {
                assert!(matches!(skus(&cesta, zly), Podpis::Neplatny(e) if e.contains("nesedí")));
            }
            // zmenený popis, pokazený podpis, kľúče v programe (skúšobný podpis nesmie prejsť)
            std::fs::write(d.join(meno_popisu), popis.replace("c2dd89c\n", "c2dd89d\n")).unwrap();
            assert!(matches!(rychlo(&cesta, &SKUSOBNE_KLUCE), Podpis::Neplatny(_)));
            std::fs::write(d.join(meno_popisu), &popis).unwrap();
            std::fs::write(d.join(meno_podpisu), b"alg=nic\n").unwrap();
            assert!(matches!(skus(&cesta, img), Podpis::Neplatny(_)));
            std::fs::write(d.join(meno_podpisu), &podpis).unwrap();
            std::fs::write(d.join("obraz.bin"), img).unwrap();
            let e = over_subor(&cesta, &d.join("obraz.bin"), &mut |_, _| {}).unwrap_err();
            assert!(e.starts_with("podpis vydavateľa: neplatný"), "{e}");
            for s in [meno_popisu, meno_podpisu] {
                std::fs::remove_file(d.join(s)).unwrap();
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
