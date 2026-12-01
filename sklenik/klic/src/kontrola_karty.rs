//! Kontrola karty pri štarte (1. 12. 2026, vlastník 22:31: „daj skontrolovať kartu … pri všetkých kartách“): po
//! dobehnutí merania, vo vlákne, len čítaním – oddiely FAT spúšťacieho nosiča (1.–4. oddiel) podľa
//! [`sklenik_korene::kontrola_fat`]. Jeden riadok do záznamu a zberaču.
//!
//! **Oprava, krok 1 (vlastník 1. 12. 23:53):** oddiel, ktorý **nie je pripojený**, má len značku nečistého
//! odpojenia a jeho tabuľka FAT je overená ako bez chýb (kópie zhodné, žiadne odkazy mimo) → značka sa zmaže
//! ([`kontrola_fat::oprav_znacky`]: 1–3 bajty). Zariadenie sa otvára výlučne (`O_EXCL` – pripojený oddiel jadro
//! nepustí) a hybrid s pripájaním nosiča počká na [`ZAPIS`]. Vstavaná pamäť (eMMC – napr. X96) sa nikdy nemení.
//! Skutočné chyby (reťazce, stratené klastre) zatiaľ len hlási – krok 2.
//!
//! Pripojený oddiel na zápis má v zavádzacom sektore značku stavu nastavenú vždy (Linux ju nastaví pri pripojení
//! a zmaže pri odpojení) – vtedy rozhoduje hlásenie jadra pri pripojení „Volume was not properly unmounted“.

use sklenik_korene::kontrola_fat::{self, Vysledok};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// Zámok zápisu na oddiely nosiča: oprava značky ho drží počas overenia a zápisu (~1 s), hybrid pri pripájaní
/// nosiča (R420) – aby sa oddiel nepripojil uprostred opravy.
pub static ZAPIS: Mutex<()> = Mutex::new(());

/// `O_EXCL` pre blokové zariadenie: otvorenie zlyhá (EBUSY), ak je oddiel pripojený.
const O_EXCL: i32 = 0o200;

/// Je `/dev/<oddiel>` pripojený na zápis? (`/proc/mounts`)
fn pripojeny_na_zapis(mounts: &str, oddiel: &str) -> bool {
    let zar = format!("/dev/{oddiel}");
    mounts.lines().any(|r| {
        let mut c = r.split_whitespace();
        c.next() == Some(zar.as_str()) && c.nth(2).is_some_and(|v| v.split(',').any(|x| x == "rw"))
    })
}

/// Hlásilo jadro pri pripojení `oddiel` nečisté odpojenie? (záznamy `/dev/kmsg`)
fn necisty_pri_pripojeni(kmsg: &str, oddiel: &str) -> bool {
    let hladane = format!("FAT-fs ({oddiel}): Volume was not properly unmounted");
    kmsg.lines().any(|r| r.contains(&hladane))
}

/// Všetky záznamy `/dev/kmsg` od štartu (neblokujúce čítanie).
fn kmsg_od_startu() -> String {
    use std::os::unix::fs::OpenOptionsExt;
    let mut text = String::new();
    let Ok(mut f) = fs::OpenOptions::new().read(true).custom_flags(0o4000).open("/dev/kmsg") else {
        return text;
    };
    let mut buf = vec![0u8; 8192];
    for _ in 0..20_000 {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                text.push_str(&String::from_utf8_lossy(&buf[..n]));
                text.push('\n');
            }
            // EPIPE = záznam sa medzitým prepísal – čítať ďalej; EAGAIN = koniec
            Err(e) if e.raw_os_error() == Some(32) => continue,
            Err(_) => break,
        }
    }
    text
}

fn skontroluj_oddiel(oddiel: &str) -> Option<std::io::Result<Vysledok>> {
    let mut f = fs::File::open(format!("/dev/{oddiel}")).ok()?;
    let mut s = [0u8; 512];
    f.read_exact(&mut s).ok()?;
    // len oddiely FAT: podpis a typ v rozšírenom bloku parametrov (FAT32 posun 82, FAT12/16 posun 54)
    let fat = s[510..512] == [0x55, 0xAA] && (&s[82..85] == b"FAT" || &s[54..57] == b"FAT");
    fat.then(|| kontrola_fat::skontroluj(&mut f))
}

/// Krok 1 opravy: zmaže značku nečistého odpojenia nepripojeného oddielu bez chýb. Vráti výsledok po oprave.
fn oprav_znacku(oddiel: &str) -> Result<Vysledok, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let _z = ZAPIS.lock().unwrap_or_else(|e| e.into_inner());
    let mut f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(O_EXCL)
        .open(format!("/dev/{oddiel}"))
        .map_err(|e| format!("výlučné otvorenie: {e}"))?;
    let (ok, v) = kontrola_fat::oprav_znacky(&mut f).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| format!("zápis na kartu: {e}"))?;
    if ok { Ok(v) } else { Err("značka ostala (tabuľka FAT nie je overená bez chýb)".into()) }
}

/// Riadok kontroly nosiča `disk` (napr. `mmcblk0`, `sda`); `popis` – „SD karta“, „USB kľúč“, „vstavaná eMMC“.
pub fn riadok(disk: &str, popis: &str) -> String {
    // nikdy nič nezapisovať do vstavanej pamäte (X96 – pokyny projektu)
    let smie_opravit = !popis.contains("eMMC");
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let kmsg = kmsg_od_startu();
    let mut casti = Vec::new();
    let (mut chyba, mut necisty) = (false, false);
    for c in 1..=4 {
        let o = crate::oddiel_merani::meno_oddielu(disk, c);
        if !Path::new("/sys/class/block").join(&o).exists() {
            continue;
        }
        let rw = pripojeny_na_zapis(&mounts, &o);
        let mut v = skontroluj_oddiel(&o);
        // pripojený oddiel: rozdiel kópií FAT môže byť len zápis práve teraz – ešte raz o 5 s
        if rw && matches!(&v, Some(Ok(x)) if x.chyba()) {
            std::thread::sleep(Duration::from_secs(5));
            v = skontroluj_oddiel(&o);
        }
        match v {
            None => {}
            Some(Err(e)) => {
                chyba = true;
                casti.push(format!("{c}. oddiel: POZOR – nedá sa prečítať ({e})"));
            }
            Some(Ok(x)) if !rw && smie_opravit && x.necisty() && !x.chyba() => match oprav_znacku(&o) {
                Ok(po) => casti.push(format!(
                    "{c}. oddiel {} (opravené: značka nečistého odpojenia zmazaná, tabuľka FAT bez chýb)",
                    kontrola_fat::popis(&po, false, false)
                )),
                Err(e) => {
                    necisty = true;
                    casti.push(format!(
                        "{c}. oddiel {} (oprava nešla: {e})",
                        kontrola_fat::popis(&x, false, false)
                    ));
                }
            },
            Some(Ok(x)) => {
                let pri_pripojeni = necisty_pri_pripojeni(&kmsg, &o);
                chyba |= x.chyba();
                necisty |= if rw { pri_pripojeni || x.fat_necisty } else { x.necisty() };
                casti.push(format!("{c}. oddiel {}", kontrola_fat::popis(&x, rw, pri_pripojeni)));
            }
        }
    }
    let rada = if chyba {
        " – POZOR: kartu vložiť do PC a vo Windows „Skenovať a opraviť“"
    } else if necisty {
        " – nie je to naliehavé: pri najbližšom vložení do PC „Skenovať a opraviť“"
    } else {
        ""
    };
    if casti.is_empty() {
        format!("kontrola karty – {popis}: žiadny oddiel FAT")
    } else {
        format!("kontrola karty – {popis}: {}{rada}", casti.join("; "))
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn pripojenie_a_hlasenie_jadra() {
        let m =
            "/dev/mmcblk0p1 /boot vfat rw,relatime,fmask=0022 0 0\n/dev/mmcblk0p2 /x vfat ro,relatime 0 0\n";
        assert!(pripojeny_na_zapis(m, "mmcblk0p1"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p2"));
        assert!(!pripojeny_na_zapis(m, "mmcblk0p3"));
        let k =
            "4,512,1234,-;FAT-fs (mmcblk0p2): Volume was not properly unmounted. Some data may be corrupt.";
        assert!(necisty_pri_pripojeni(k, "mmcblk0p2"));
        assert!(!necisty_pri_pripojeni(k, "mmcblk0p1"));
    }
}
