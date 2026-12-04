//! A11: rola **server zberača meraní** (`rola=zberac` v SKLENIK.TXT, RPi č. 7) – projektový dokument
//! `claude/server-zberaca.md`.
//!
//! Správca systému (KLÍČ) kartu najprv skontroluje (2. 12. 2026 – [`crate::kontrola_karty`], raz za štart, pred
//! pripojením; nepripojené oddiely s chybami opraví podľa rovnakých pravidiel ako na krabičkách), potom pripojí
//! oddiel FAT karty natrvalo (zberač zapisuje každý záznam s `fsync`), kľúč domácnosti z nastavenia karty dá
//! zberaču do súboru v `/run` (tmpfs) a spustí `orchidea-zberac --server`.
//! Po páde ho spustí znova (10 s, potom dlhšie – najviac 5 min). Zariadenie v tejto role nemeria.
//!
//! **R271:** merania a balíky aktualizácie sú na **druhom oddiele karty `MERANIA`** (zvyšok karty – prvý oddiel má
//! 256 MiB, na nových kartách od A19 1 GiB). Ak ešte nie je, server ho vytvorí sám ([`crate::oddiel_merani`]),
//! doterajšie merania naň skopíruje (nič nemaže, len staré balíky aktualizácie z prvého oddielu – sú to programy,
//! nie merania) a ďalej píše tam. Ak druhý oddiel nejde, zberač beží ako doteraz na prvom.

use crate::{oddiel_merani, sys};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Program zberača v systéme v pamäti (zostavuje CI pre aarch64).
pub const PROGRAM: &str = "/usr/bin/orchidea-zberac";
/// Kde je oddiel karty pripojený natrvalo (samomeranie používa vlastný bod `/run/karta`).
const BOD: &str = "/run/zberac-karta";
/// Priečinok nastavenia zberača (kľúč domácnosti) – v pamäti.
const NASTAVENIE: &str = "/run/orchidea-zberac";
/// R271: kam sa pripojí druhý oddiel karty (merania).
const BOD_MERANI: &str = "/run/zberac-merania";
/// Značka v priečinku meraní druhého oddielu: doterajšie merania z prvého oddielu sú skopírované.
const ZNACKA_PRENOSU: &str = ".prenesene-z-oddielu-1";
/// Priečinok balíkov aktualizácie v priečinku meraní (zberač, `_aktualizacia`).
const BALIKY: &str = "_aktualizacia";

/// Je rola zariadenia server zberača?
pub fn je_server(n: &sklenik_karta::NastavenieZariadenia) -> bool {
    n.rola.as_deref() == Some("zberac")
}

/// Pripraví kartu a kľúč a spustí strážené vlákno so zberačom. `oddiel` = oddiel karty (napr. `mmcblk0p1`).
pub fn spusti(oddiel: &str, kluc: Option<[u8; 32]>, hlas: fn(&str)) {
    let Some(kluc) = kluc else {
        hlas("server zberača: na karte chýba kľúč domácnosti – zapíšte kartu ORCHIDEA Zapisovačom");
        return;
    };
    if !Path::new(PROGRAM).exists() {
        hlas("server zberača: program zberača v systéme chýba (starší systém – počkajte na aktualizáciu)");
        return;
    }
    let text = format!("{}\n", sklenik_korene::zber::kluc_do_textu(&kluc));
    if let Err(e) = std::fs::create_dir_all(NASTAVENIE)
        .and_then(|_| std::fs::write(Path::new(NASTAVENIE).join("zberac-kluc.txt"), text))
    {
        hlas(&format!("server zberača: kľúč sa nedá pripraviť ({e})"));
        return;
    }
    let oddiel = oddiel.to_string();
    let _ = std::thread::Builder::new().name("server-zberaca".into()).spawn(move || {
        // kontrola karty aj na serveri (2. 12. 2026) – raz za štart, kým nie je pripojený žiadny oddiel karty, aby
        // sa dala aj oprava podľa rovnakých pravidiel ako na krabičkách (cesta R279 tu nebeží – server nemeria)
        kontrola_karty(&oddiel, hlas);
        let _ = std::fs::create_dir_all(BOD);
        if let Err(e) = crate::kontrola_karty::pripoj_fat(
            &format!("/dev/{oddiel}"),
            BOD,
            sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
        ) {
            hlas(&format!("server zberača: karta sa nedá pripojiť na zápis ({e})"));
            return;
        }
        let na_karte = Path::new(BOD).join(crate::samomeranie::PRIECINOK);
        let priecinok = match oddiel_merani_pripoj(&oddiel, hlas) {
            Some(bod) => match prenes_merania(&na_karte, &bod.join(crate::samomeranie::PRIECINOK)) {
                Ok(p) => {
                    hlas(&format!(
                        "server zberača: merania na druhom oddiele karty (R271) · {}",
                        p.display()
                    ));
                    p
                }
                Err(e) => {
                    hlas(&format!(
                        "server zberača: prenos meraní na druhý oddiel zlyhal ({e}) – ostávajú na prvom"
                    ));
                    na_karte
                }
            },
            None => na_karte,
        };
        // R277: dohľad servera – námaha činností raz za minútu do MERANIA/_server/
        let disk = fs::canonicalize(format!("/sys/class/block/{oddiel}"))
            .ok()
            .and_then(|p| p.parent().and_then(|d| d.file_name()).map(|m| m.to_string_lossy().to_string()))
            .unwrap_or_else(|| "mmcblk0".into());
        crate::dohlad_servera::spusti(priecinok.clone(), disk);
        let mut pauza = Duration::from_secs(10);
        loop {
            let zaciatok = std::time::Instant::now();
            let stav = Command::new(PROGRAM)
                .args(["--server", "--priecinok"])
                .arg(&priecinok)
                .env("ORCHIDEA_NASTAVENIE", NASTAVENIE)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .and_then(|mut c| {
                    crate::dohlad_servera::PID_ZBERACA.store(c.id(), std::sync::atomic::Ordering::Relaxed);
                    let s = c.wait();
                    crate::dohlad_servera::PID_ZBERACA.store(0, std::sync::atomic::Ordering::Relaxed);
                    s
                });
            hlas(&format!("server zberača skončil ({stav:?}) – spustím ho znova o {} s", pauza.as_secs()));
            // beh dlhší ako hodina = nie opakovaný pád → krátka pauza znova
            pauza = if zaciatok.elapsed() > Duration::from_secs(3600) {
                Duration::from_secs(10)
            } else {
                (pauza * 2).min(Duration::from_secs(300))
            };
            std::thread::sleep(pauza);
        }
    });
    hlas("server zberača spustený (A11) – zariadenie nemeria, zbiera merania krabičiek");
}

/// Kontrola karty servera ([`crate::kontrola_karty`]): všetky oddiely FAT disku prvého oddielu `oddiel`, oprava len
/// nepripojených. Riadok do záznamu (`hlas`) aj zberaču ako hlásenie (denník servera, `_prehlad.txt`).
fn kontrola_karty(oddiel: &str, hlas: fn(&str)) {
    let Some(disk) = oddiel_merani::disk_oddielu(oddiel) else {
        hlas(&format!("kontrola karty servera: disk oddielu {oddiel} sa nenašiel"));
        return;
    };
    let r = crate::kontrola_karty::riadok(&disk, crate::zaznam::druh_disku(&disk).0);
    hlas(&r);
    crate::zber::hlasenie(&r);
}

/// R271: nájde alebo vytvorí druhý oddiel karty s menovkou `MERANIA` a pripojí ho; `None` = ostáva prvý oddiel.
fn oddiel_merani_pripoj(oddiel: &str, hlas: fn(&str)) -> Option<PathBuf> {
    let druhy = oddiel_merani::zaisti_druhy(oddiel, oddiel_merani::MENOVKA, hlas)?;
    // len náš oddiel: zavádzací sektor FAT32 s menovkou MERANIA (server) alebo ORCHIDEA (Zapisovač, R274)
    let zs = fs::File::open(format!("/dev/{druhy}")).and_then(|mut f| oddiel_merani::citaj_sektor(&mut f, 0));
    if !zs.as_ref().is_ok_and(oddiel_merani::je_nas_zvazok) {
        hlas(&format!(
            "server zberača: {druhy} nie je oddiel MERANIA/ORCHIDEA – merania ostávajú na prvom oddiele"
        ));
        return None;
    }
    let _ = fs::create_dir_all(BOD_MERANI);
    if let Err(e) = crate::kontrola_karty::pripoj_fat(
        &format!("/dev/{druhy}"),
        BOD_MERANI,
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
    ) {
        hlas(&format!("server zberača: oddiel MERANIA sa nedá pripojiť ({e})"));
        return None;
    }
    Some(PathBuf::from(BOD_MERANI))
}

/// R271: raz skopíruje merania z prvého oddielu (`z`) do priečinka meraní druhého (`kam`) – bez prepisovania,
/// s overením dĺžky; balíky aktualizácie (`_aktualizacia/`) sa nekopírujú (server si ich stiahne znova) a z prvého
/// oddielu sa uvoľnia (programy, nie merania – miesto pre aktualizácie KLÍČA). Vráti `kam`.
fn prenes_merania(z: &Path, kam: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(kam)?;
    if !kam.join(ZNACKA_PRENOSU).exists() && z.is_dir() {
        kopiruj(z, kam, true)?;
        fs::write(kam.join(ZNACKA_PRENOSU), "merania z prvého oddielu karty skopírované (R271)\n")?;
    }
    if kam.join(ZNACKA_PRENOSU).exists() {
        let _ = fs::remove_dir_all(z.join(BALIKY));
    }
    Ok(kam.to_path_buf())
}

/// Rekurzívna kópia bez prepisovania (existujúci súbor rovnakej dĺžky sa preskočí, inej dĺžky = chyba).
fn kopiruj(z: &Path, kam: &Path, koren: bool) -> io::Result<()> {
    for e in fs::read_dir(z)? {
        let e = e?;
        let (zdroj, ciel) = (e.path(), kam.join(e.file_name()));
        if koren && e.file_name() == BALIKY {
            continue;
        }
        if zdroj.is_dir() {
            fs::create_dir_all(&ciel)?;
            kopiruj(&zdroj, &ciel, false)?;
        } else if let Ok(m) = fs::metadata(&ciel) {
            if m.len() != fs::metadata(&zdroj)?.len() {
                return Err(io::Error::other(format!("{} už je s inou dĺžkou", ciel.display())));
            }
        } else {
            fs::copy(&zdroj, &ciel)?;
            if fs::metadata(&ciel)?.len() != fs::metadata(&zdroj)?.len() {
                return Err(io::Error::other(format!("{}: kópia nesedí", ciel.display())));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prenos_merani_bez_prepisovania_a_bez_balikov() {
        let d = std::env::temp_dir().join(format!("klic-r271-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (z, kam) = (d.join("fat/MERANIA"), d.join("merania/MERANIA"));
        fs::create_dir_all(z.join("03 RPi (b8-27-eb-00-00-01)/2026-11-29 07-50 e0f6713")).unwrap();
        fs::create_dir_all(z.join("_aktualizacia/klic-aarch64")).unwrap();
        fs::write(z.join("03 RPi (b8-27-eb-00-00-01)/2026-11-29 07-50 e0f6713/01-RPi.txt"), "zaznam")
            .unwrap();
        fs::write(z.join("_dennik-servera.txt"), "riadok\n").unwrap();
        fs::write(z.join("_aktualizacia/klic-aarch64/init"), "program").unwrap();
        assert_eq!(prenes_merania(&z, &kam).unwrap(), kam);
        assert_eq!(
            fs::read_to_string(kam.join("03 RPi (b8-27-eb-00-00-01)/2026-11-29 07-50 e0f6713/01-RPi.txt"))
                .unwrap(),
            "zaznam"
        );
        assert!(kam.join("_dennik-servera.txt").exists() && kam.join(ZNACKA_PRENOSU).exists());
        assert!(!kam.join("_aktualizacia").exists(), "balíky sa nekopírujú");
        assert!(!z.join("_aktualizacia").exists(), "balíky na prvom oddiele uvoľnené");
        assert!(
            z.join("03 RPi (b8-27-eb-00-00-01)/2026-11-29 07-50 e0f6713/01-RPi.txt").exists(),
            "merania ostávajú"
        );
        // druhý štart: nič sa nekopíruje znova ani neprepisuje
        fs::write(kam.join("_dennik-servera.txt"), "riadok\nnovy\n").unwrap();
        prenes_merania(&z, &kam).unwrap();
        assert_eq!(fs::read_to_string(kam.join("_dennik-servera.txt")).unwrap(), "riadok\nnovy\n");
        let _ = fs::remove_dir_all(&d);
    }
}
