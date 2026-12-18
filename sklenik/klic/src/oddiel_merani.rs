//! R271: druhý oddiel karty – spoločný kód je v KORENIACH ([`sklenik_korene::oddiel`], R274 – používa ho aj
//! Zapisovač). Tu mená, ktoré používa správca systému (server zberača, hybridný obraz), a vytvorenie oddielu na
//! spúšťacom disku (server R271, krabičky R279).

use crate::sys;
use std::fs;
use std::path::Path;
use std::time::Duration;

pub use sklenik_korene::oddiel::{
    MENOVKA, MENOVKA_KARTY, SEKTOR, citaj_sektor, je_nas_zvazok, meno_oddielu, vytvor,
};

/// Disk, na ktorom je oddiel (`mmcblk0p1` → `mmcblk0`, `sda1` → `sda`).
pub fn disk_oddielu(oddiel: &str) -> Option<String> {
    fs::canonicalize(format!("/sys/class/block/{oddiel}"))
        .ok()?
        .parent()?
        .file_name()
        .map(|m| m.to_string_lossy().to_string())
}

/// H327: smie sa na disku `disk` druhu `skratka` ([`crate::zaznam::druh_disku`]) meniť tabuľka oddielov? Len karta
/// SD a USB disk – eMMC, neznámy typ `mmcblk` (má skratku eMMC) ani iné zariadenia (NVMe, zram, loop…) nie.
pub fn smie_dostat_oddiel(disk: &str, skratka: &str) -> bool {
    (disk.starts_with("mmcblk") && skratka == "SD") || (disk.starts_with("sd") && skratka == "USB")
}

/// Zaistí druhý oddiel FAT32 na disku prvého oddielu `oddiel`: ak už je (v jadre), vráti jeho meno; ak nie je
/// a za prvým oddielom je aspoň 2 GiB voľného miesta, vytvorí ho s menovkou `menovka` (KORENE – MBR len jeden
/// záznam, FAT32 do nepridelenej oblasti, overenie čítaním) a ohlási jadru (BLKPG). `None` – oddiel nie je
/// a nevznikol (dôvod ohlási `hlas`).
///
/// **H327:** vnútorná pamäť (eMMC) a `mmcblk` neznámeho typu sa odmietnu tu, nie až u volajúceho – tabuľka oddielov
/// vnútornej pamäte TV krabičky sa nesmie zmeniť za žiadnych okolností (Android ostáva nedotknutý).
pub fn zaisti_druhy(oddiel: &str, menovka: &[u8; 11], hlas: fn(&str)) -> Option<String> {
    let disk = disk_oddielu(oddiel)?;
    let druhy = meno_oddielu(&disk, 2);
    if Path::new("/sys/class/block").join(&druhy).exists() {
        return Some(druhy);
    }
    // H327: až tu – existujúci oddiel sa len vráti (nič sa nezapisuje), nový sa na vnútornej pamäti nezakladá
    if !smie_dostat_oddiel(&disk, crate::zaznam::druh_disku(&disk).1) {
        hlas(&format!(
            "druhý oddiel karty: disk {disk} je vnútorná pamäť alebo neznámy typ – nič sa nemení (H327)"
        ));
        return None;
    }
    let sektorov: u64 = fs::read_to_string(format!("/sys/block/{disk}/size")).ok()?.trim().parse().ok()?;
    let mut d = match fs::OpenOptions::new().read(true).write(true).open(format!("/dev/{disk}")) {
        Ok(d) => d,
        Err(e) => {
            hlas(&format!("druhý oddiel karty: disk {disk} sa nedá otvoriť ({e})"));
            return None;
        }
    };
    let cislo = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x4F52_4348, |t| t.as_secs() as u32);
    let z = match vytvor(&mut d, sektorov, cislo, menovka, &mut |d| d.sync_all()) {
        Ok(z) => z,
        Err(e) => {
            hlas(&format!("druhý oddiel karty sa nevytvoril – {e}"));
            return None;
        }
    };
    let mib = (u64::from(z.dlzka) * SEKTOR) >> 20;
    let meno = String::from_utf8_lossy(menovka).trim().to_string();
    hlas(&format!("vytvorený druhý oddiel karty {meno} (FAT32, {mib} MiB) na {disk}"));
    if let Err(e) = sys::pridaj_oddiel(&d, 2, u64::from(z.zaciatok) * SEKTOR, u64::from(z.dlzka) * SEKTOR) {
        hlas(&format!("druhý oddiel karty: jadro ho uvidí až po reštarte ({e})"));
        return None;
    }
    // uzol zariadenia vytvorí devtmpfs hneď po ohlásení oddielu
    for _ in 0..30 {
        if Path::new(&format!("/dev/{druhy}")).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Some(druhy)
}

#[cfg(test)]
mod testy {
    use super::smie_dostat_oddiel;

    /// H327: tabuľka oddielov sa mení len na karte SD a USB disku – nikdy na vnútornej pamäti ani pri neistote.
    #[test]
    fn h327_druhy_oddiel_len_na_karte_a_usb() {
        assert!(smie_dostat_oddiel("mmcblk0", "SD"));
        assert!(smie_dostat_oddiel("sda", "USB"));
        // eMMC aj neznámy typ (druh_disku ho hlási ako eMMC)
        assert!(!smie_dostat_oddiel("mmcblk2", "eMMC"));
        assert!(!smie_dostat_oddiel("nvme0n1", "NVMe"));
        assert!(!smie_dostat_oddiel("loop0", "disk"));
        assert!(!smie_dostat_oddiel("sda", "SD"));
        assert!(!smie_dostat_oddiel("mmcblk0", "USB"));
    }
}
