//! **H460 2. fáza – uložená knižnica titulov S3 (strana zberača)** – protokol v [`sklenik_korene::kniznica_s3`].
//! Krabička, ktorá knižnicu stiahla zo servera S3, ju sem nahrá po častiach; ostatné krabičky domácnosti s tým istým
//! (osoleným) kľúčom servera a účtu si ju odtiaľto stiahnu. **Zberač na server S3 nikdy nechodí.**
//!
//! - Súbor `MERANIA\_kniznica-s3\<kľúč>.txt` – len **prepis vlastného súboru** novšou verziou (atomicky cez
//!   `<kľúč>.txt.novy`), skladanie častí v `<kľúč>.nahrava` (pri ďalšom nahrávaní sa prepíše). Nič sa nemaže.
//! - Nahráva len server zberača; PC zrkadlo (súbor dostane synchronizáciou) len odpovedá.
//! - Do okna len veľkosť – nikdy obsah, kľúč ani tituly.

use std::io::Write;
use std::path::{Path, PathBuf};

use sklenik_korene::kniznica_s3 as kk;

fn priecinok(koren: &Path) -> PathBuf {
    koren.join(kk::PRIECINOK)
}

/// Odpoveď krabičke na [`kk::ZIADOST`]: časť knižnice, `nic`, alebo prijatie nahrávanej časti; popis do okna (len
/// veľkosť, pri dokončenom nahrávaní či prvej časti sťahovania).
pub fn odpoved_krabicke(
    koren: &Path,
    obsah: &[u8],
    server: bool,
) -> Result<(Vec<u8>, Option<String>), String> {
    let z = kk::ziadost_z_bajtov(obsah).map_err(str::to_string)?;
    let d = priecinok(koren);
    let hotovy = d.join(format!("{}{}", z.kluc, kk::PRIPONA));
    let Some((cas, celkom)) = z.nahraj else {
        let subor = std::fs::read(&hotovy).ok();
        let o = kk::odpoved_zo_suboru(subor.as_deref(), &z);
        let popis = match &o {
            kk::Odpoved::Cast { celkom, .. } if z.od == 0 => {
                Some(format!("knižnica S3 – odovzdaná ({celkom} B)"))
            }
            _ => None,
        };
        return Ok((kk::odpoved_do_bajtov(&o), popis));
    };
    if !server {
        // PC zrkadlo neukladá (súbor dostane od servera synchronizáciou)
        return Ok((kk::odpoved_do_bajtov(&kk::Odpoved::Prijate), None));
    }
    std::fs::create_dir_all(&d).map_err(|e| format!("priečinok ({:?})", e.kind()))?;
    let docasny = d.join(format!("{}{}", z.kluc, kk::PRIPONA_CASTI));
    let ma = std::fs::metadata(&docasny).map(|m| m.len()).unwrap_or(0);
    let mut f = if z.od == 0 {
        std::fs::File::create(&docasny)
    } else if ma == z.od {
        std::fs::OpenOptions::new().append(true).open(&docasny)
    } else {
        return Err("zlý posun nahrávania".into());
    }
    .map_err(|e| format!("súbor ({:?})", e.kind()))?;
    f.write_all(&z.data).and_then(|_| f.sync_all()).map_err(|e| format!("zápis ({:?})", e.kind()))?;
    drop(f);
    if z.od + z.data.len() as u64 != celkom {
        return Ok((kk::odpoved_do_bajtov(&kk::Odpoved::Prijate), None));
    }
    // posledná časť: novšia knižnica prepíše uloženú (staršia sa zahodí bez zmeny)
    let stary = std::fs::read(&hotovy).ok().and_then(|b| kk::subor_z_bajtov(&b).map(|(c, _)| c));
    if stary.is_some_and(|s| s >= cas) {
        return Ok((kk::odpoved_do_bajtov(&kk::Odpoved::Prijate), None));
    }
    let obsah = std::fs::read(&docasny).map_err(|e| format!("čítanie ({:?})", e.kind()))?;
    let novy = d.join(format!("{}{}.novy", z.kluc, kk::PRIPONA));
    std::fs::write(&novy, kk::subor_do_bajtov(cas, &obsah))
        .and_then(|_| std::fs::rename(&novy, &hotovy))
        .map_err(|e| format!("uloženie ({:?})", e.kind()))?;
    Ok((kk::odpoved_do_bajtov(&kk::Odpoved::Prijate), Some(format!("knižnica S3 – uložená ({celkom} B)"))))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn h460_nahraj_po_castiach_a_stiahni() {
        // vo WebAssembly (WASI) v pracovnom priečinku – temp_dir tam nie je
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let koren = zaklad.join(format!("zberac-kniznica-s3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&koren);
        let kluc = "0123456789abcdef".to_string();
        let obsah: Vec<u8> = (0..kk::CAST + 100).map(|i| (i % 251) as u8).collect();
        let nahraj = |od: usize, po: usize, cas: u64, server: bool| {
            let z = kk::Ziadost {
                kluc: kluc.clone(),
                od: od as u64,
                nahraj: Some((cas, obsah.len() as u64)),
                data: obsah[od..po].to_vec(),
            };
            odpoved_krabicke(&koren, &kk::ziadost_do_bajtov(&z), server)
        };
        let stiahni = |od: u64| {
            let z = kk::Ziadost { kluc: kluc.clone(), od, ..Default::default() };
            kk::odpoved_z_bajtov(&odpoved_krabicke(&koren, &kk::ziadost_do_bajtov(&z), true).unwrap().0)
                .unwrap()
        };
        assert_eq!(stiahni(0), kk::Odpoved::Nic);
        // PC zrkadlo neukladá
        nahraj(0, kk::CAST, 50, false).unwrap();
        assert!(!priecinok(&koren).exists());
        let (_, p) = nahraj(0, kk::CAST, 100, true).unwrap();
        assert!(p.is_none());
        assert!(nahraj(5, 10, 100, true).is_err(), "zlý posun");
        let (_, p) = nahraj(kk::CAST, obsah.len(), 100, true).unwrap();
        assert!(p.unwrap().contains("uložená"));
        let mut prijate = Vec::new();
        let mut od = 0;
        loop {
            let kk::Odpoved::Cast { cas, celkom, dalej, data } = stiahni(od) else { panic!() };
            assert_eq!(cas, 100);
            prijate.extend(data);
            od = dalej;
            if dalej == celkom {
                break;
            }
        }
        assert_eq!(prijate, obsah);
        // staršia knižnica uloženú neprepíše
        nahraj(0, kk::CAST, 90, true).unwrap();
        nahraj(kk::CAST, obsah.len(), 90, true).unwrap();
        assert!(matches!(stiahni(0), kk::Odpoved::Cast { cas: 100, .. }));
        let _ = std::fs::remove_dir_all(&koren);
    }
}
