//! A17 (3. 12. 2026): staré merania z 1. oddielu karty na 2. oddiel.
//!
//! Prvý oddiel (FAT, 256 MiB; na nových kartách od A19 1 GiB) nesie systém v pamäti, firmvér a **aktualizácie
//! (R264)**. Záznamy samomerania (`MERANIA/NN-…txt` a snímky obrazovky `NN-…-00min.png`, `-03min.png`) ho pri
//! každom štarte zväčšujú o ~0,3 MB.
//! Na 03 RPi 3 B+ kovový chladič ich bolo 3. 12. ~30 MB a aktualizácia 8568c8c sa nezmestila.
//!
//! **Nič sa nemaže:** po skončení merania (HOTOVÉ) sa súbory behov starších ako posledných [`PONECHAJ_BEHOV`]
//! skopírujú na 2. oddiel (FAT32, desiatky GB voľných) do `MERANIA-ARCHIV/`, kópia sa overí čítaním (veľkosť aj
//! obsah) a až potom sa súbor na 1. oddiele zmaže. Súbor, ktorého kópia nesedí, ostáva na 1. oddiele.
//! Nečíslované súbory (`SPOLU.TXT`, `VIDEO-BEZI.TXT` …) sa nepresúvajú – do `SPOLU.TXT` sa pripisuje.
//! Texty záznamov dostal aj zberač meraní (R247); snímky obrazovky sú len na karte – preto archív, nie mazanie.

use std::fs;
use std::io::Write;
use std::path::Path;

/// Koľko posledných behov ostáva na 1. oddiele (vlastník ich vidí po vložení karty do PC).
pub const PONECHAJ_BEHOV: u32 = 5;
/// Priečinok archívu na 2. oddiele.
pub const ARCHIV: &str = "MERANIA-ARCHIV";
const BOD_PRVEHO: &str = "/run/karta-archiv-1";
const BOD_DRUHEHO: &str = "/run/karta-archiv-2";
/// Po HOTOVÉ sa počká – kontrola karty a zápis posledného záznamu majú prednosť.
const ODKLAD: std::time::Duration = std::time::Duration::from_secs(90);

/// Číslo behu zo mena súboru záznamu (`07-RPi-…txt` → 7); nečíslované mená → `None`.
fn cislo_behu(meno: &str) -> Option<u32> {
    let (c, zvysok) = meno.split_once('-')?;
    (c.len() >= 2 && c.bytes().all(|b| b.is_ascii_digit()) && !zvysok.is_empty()).then(|| c.parse().ok())?
}

/// Ktoré súbory presunúť: číslované súbory behov starších ako posledných `ponechaj` (podľa najvyššieho čísla).
pub fn na_presun(mena: &[String], ponechaj: u32) -> Vec<String> {
    let Some(posledny) = mena.iter().filter_map(|m| cislo_behu(m)).max() else { return Vec::new() };
    let hranica = posledny.saturating_sub(ponechaj.saturating_sub(1));
    let mut v: Vec<String> =
        mena.iter().filter(|m| cislo_behu(m).is_some_and(|c| c < hranica)).cloned().collect();
    v.sort();
    v
}

/// Druhý oddiel toho istého disku (`mmcblk0p1` → `mmcblk0p2`, `sda1` → `sda2`).
pub fn druhy_oddiel(prvy: &str) -> Option<String> {
    let zaklad = prvy.strip_suffix('1')?;
    (!zaklad.is_empty()).then(|| format!("{zaklad}2"))
}

/// Presunie `mena` z priečinka `zdroj` do `ciel`: kópia, `fsync`, overenie čítaním, až potom zmazanie zdroja.
/// Vráti (presunuté súbory, bajty, preskočené). Súbor, ktorý v cieli už je s iným obsahom, ostáva.
pub fn presun_v(zdroj: &Path, ciel: &Path, mena: &[String]) -> std::io::Result<(usize, u64, usize)> {
    fs::create_dir_all(ciel)?;
    let (mut presunute, mut bajty, mut preskocene) = (0usize, 0u64, 0usize);
    for meno in mena {
        let z = zdroj.join(meno);
        let Ok(data) = fs::read(&z) else {
            preskocene += 1;
            continue;
        };
        let c = ciel.join(meno);
        match fs::read(&c) {
            Ok(uz) if uz == data => {}
            Ok(_) => {
                preskocene += 1;
                continue;
            }
            Err(_) => {
                let mut f = fs::File::create(&c)?;
                f.write_all(&data)?;
                f.sync_all()?;
                drop(f);
                if fs::read(&c).ok().as_deref() != Some(&data[..]) {
                    let _ = fs::remove_file(&c);
                    preskocene += 1;
                    continue;
                }
            }
        }
        fs::remove_file(&z)?;
        presunute += 1;
        bajty += data.len() as u64;
    }
    Ok((presunute, bajty, preskocene))
}

/// Po HOTOVÉ vo vlastnom vlákne s najnižšou prioritou: presun starých meraní na nosiči spúšťacieho disku `disk`.
pub fn spusti(disk: Option<String>) {
    let _ = std::thread::Builder::new().name("archiv-merani".into()).spawn(move || {
        std::thread::sleep(ODKLAD);
        let _ = crate::sys::nizka_priorita();
        if let Some(t) = presun(disk.as_deref()) {
            crate::linux::hlas(&t);
            crate::zber::hlasenie(&t);
        }
    });
}

/// Jeden presun; vráti riadok do záznamu (nič – nebolo čo presúvať alebo chýba 2. oddiel FAT).
fn presun(disk: Option<&str>) -> Option<String> {
    use crate::sys;
    let nosic = crate::zaznam::najdi_nosice(disk).into_iter().next()?;
    let druhy = druhy_oddiel(&nosic.oddiel)?;
    if !crate::zaznam::je_fat_oddiel(&druhy) {
        return None;
    }
    let priznaky = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME;
    let _ = fs::create_dir_all(BOD_PRVEHO);
    let _ = fs::create_dir_all(BOD_DRUHEHO);
    if let Err(e) = crate::kontrola_karty::pripoj_fat(&format!("/dev/{}", nosic.oddiel), BOD_PRVEHO, priznaky)
    {
        return Some(format!("merania (A17): 1. oddiel sa nedá pripojiť – {e}"));
    }
    let vysledok = (|| -> Result<Option<String>, String> {
        let zdroj = Path::new(BOD_PRVEHO).join(crate::samomeranie::PRIECINOK);
        let mena: Vec<String> = fs::read_dir(&zdroj)
            .map_err(|e| format!("MERANIA: {e}"))?
            .flatten()
            .map(|z| z.file_name().to_string_lossy().into_owned())
            .collect();
        let vyber = na_presun(&mena, PONECHAJ_BEHOV);
        if vyber.is_empty() {
            return Ok(None);
        }
        crate::kontrola_karty::pripoj_fat(&format!("/dev/{druhy}"), BOD_DRUHEHO, priznaky)
            .map_err(|e| format!("2. oddiel ({druhy}) sa nedá pripojiť – {e}"))?;
        let r = presun_v(&zdroj, &Path::new(BOD_DRUHEHO).join(ARCHIV), &vyber);
        let _ = sys::odpoj(BOD_DRUHEHO);
        let (n, b, p) = r.map_err(|e| format!("presun: {e}"))?;
        let volne = sys::volne_bajty(BOD_PRVEHO)
            .map(|v| format!(", na 1. oddiele voľných {} MB", v >> 20))
            .unwrap_or_default();
        Ok(Some(format!(
            "merania (A17): {n} súborov ({:.1} MB) presunutých z 1. oddielu na 2. oddiel ({ARCHIV}){}{volne} – \
             na 1. oddiele ostáva posledných {PONECHAJ_BEHOV} behov",
            b as f64 / 1_048_576.0,
            if p > 0 { format!(", {p} ostalo (kópia nesedí)") } else { String::new() }
        )))
    })();
    let _ = sys::odpoj(BOD_PRVEHO);
    sys::zapis_vyrovnavacie();
    match vysledok {
        Ok(t) => t,
        Err(e) => Some(format!(
            "merania (A17): presun na 2. oddiel zlyhal – {e} (nič sa nezmazalo bez overenej kópie)"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vyber_starych_behov() {
        let mena: Vec<String> = [
            "01-RPi-SD-00min.png",
            "01-RPi-SD.txt",
            "02-RPi-SD.txt",
            "05-RPi-SD.txt",
            "06-RPi-SD-03min.png",
            "07-RPi-SD.txt",
            "09-RPi-SD.txt",
            "SPOLU.TXT",
            "VIDEO-BEZI.TXT",
            "1-zle.txt",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        // posledný beh 9, ponechať 5 → 05 až 09 ostávajú
        assert_eq!(na_presun(&mena, 5), ["01-RPi-SD-00min.png", "01-RPi-SD.txt", "02-RPi-SD.txt"]);
        assert!(na_presun(&mena, 20).is_empty());
        assert!(na_presun(&["SPOLU.TXT".to_string()], 5).is_empty());
        assert_eq!(cislo_behu("92-RPi-3-B-Plus-Rev-1.4-a60416-SD.txt"), Some(92));
        assert_eq!(cislo_behu("100-x.txt"), Some(100));
        assert_eq!(cislo_behu("VIDEO-BEZI.TXT"), None);
    }

    #[test]
    fn druhy_oddiel_disku() {
        assert_eq!(druhy_oddiel("mmcblk0p1").as_deref(), Some("mmcblk0p2"));
        assert_eq!(druhy_oddiel("sda1").as_deref(), Some("sda2"));
        assert_eq!(druhy_oddiel("sda2"), None);
        assert_eq!(druhy_oddiel("1"), None);
    }

    #[test]
    fn presun_s_overenim() {
        let d = std::env::temp_dir().join(format!("archiv-merani-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (z, c) = (d.join("MERANIA"), d.join(ARCHIV));
        fs::create_dir_all(&z).unwrap();
        fs::create_dir_all(&c).unwrap();
        fs::write(z.join("01-a.txt"), b"prvy").unwrap();
        fs::write(z.join("02-a.png"), b"druhy").unwrap();
        fs::write(z.join("03-a.txt"), b"novy").unwrap();
        fs::write(c.join("02-a.png"), b"druhy").unwrap(); // už skopírovaný (prerušený predošlý presun)
        fs::write(c.join("03-a.txt"), b"iny obsah").unwrap(); // kolízia mien – zdroj ostane
        let mena: Vec<String> =
            ["01-a.txt", "02-a.png", "03-a.txt", "04-chyba.txt"].map(String::from).to_vec();
        let (n, b, p) = presun_v(&z, &c, &mena).unwrap();
        assert_eq!((n, b, p), (2, 9, 2));
        assert!(!z.join("01-a.txt").exists() && !z.join("02-a.png").exists());
        assert_eq!(fs::read(c.join("01-a.txt")).unwrap(), b"prvy");
        assert_eq!(fs::read(z.join("03-a.txt")).unwrap(), b"novy", "pri kolízii sa nič nezmaže");
        let _ = fs::remove_dir_all(&d);
    }
}
