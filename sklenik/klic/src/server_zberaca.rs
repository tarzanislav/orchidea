//! A11: rola **server zberača meraní** (`rola=zberac` v SKLENIK.TXT, RPi č. 7) – projektový dokument
//! `claude/server-zberaca.md`.
//!
//! Správca systému (KLÍČ) pripojí oddiel FAT karty natrvalo (zberač zapisuje každý záznam s `fsync`), kľúč
//! domácnosti z nastavenia karty dá zberaču do súboru v `/run` (tmpfs) a spustí `orchidea-zberac --server`.
//! Po páde ho spustí znova (10 s, potom dlhšie – najviac 5 min). Zariadenie v tejto role nemeria.

use crate::sys;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Program zberača v systéme v pamäti (zostavuje CI pre aarch64).
pub const PROGRAM: &str = "/usr/bin/orchidea-zberac";
/// Kde je oddiel karty pripojený natrvalo (samomeranie používa vlastný bod `/run/karta`).
const BOD: &str = "/run/zberac-karta";
/// Priečinok nastavenia zberača (kľúč domácnosti) – v pamäti.
const NASTAVENIE: &str = "/run/orchidea-zberac";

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
    let _ = std::fs::create_dir_all(BOD);
    if let Err(e) = sys::pripoj_s_volbami(
        &format!("/dev/{oddiel}"),
        BOD,
        "vfat",
        sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | sys::MS_NOATIME,
        sys::VOLBY_FAT,
    ) {
        hlas(&format!("server zberača: karta sa nedá pripojiť na zápis ({e})"));
        return;
    }
    let text = format!("{}\n", sklenik_korene::zber::kluc_do_textu(&kluc));
    if let Err(e) = std::fs::create_dir_all(NASTAVENIE)
        .and_then(|_| std::fs::write(Path::new(NASTAVENIE).join("zberac-kluc.txt"), text))
    {
        hlas(&format!("server zberača: kľúč sa nedá pripraviť ({e})"));
        return;
    }
    let priecinok = Path::new(BOD).join(crate::samomeranie::PRIECINOK);
    let _ = std::thread::Builder::new().name("server-zberaca".into()).spawn(move || {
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
                .status();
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
