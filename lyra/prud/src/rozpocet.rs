//! **Rozpočet vyrovnávacej pamäte podľa krabičky** – koľko bajtov smie mať fronta paketov dopredu.
//!
//! Klient S3 pre počítač drží stovky MiB dopredu; na RPi 3 B+ (1 GB pamäte, z toho časť pre GPU a obraz) by to
//! vyhnalo systém do nedostatku pamäte. LÝRA berie podľa celkovej pamäte systému:
//!
//! | pamäť systému | rozpočet | krabička (príklad) |
//! |---|---|---|
//! | do 1,25 GiB | 64 MiB | 03 RPi 3 B+ kovový chladič (1 GB) |
//! | do 2,5 GiB | 128 MiB | 2 GB dosky |
//! | viac | 256 MiB | 4 GB a viac |
//!
//! 64 MiB pri 20 Mb/s (film 1080p HEVC) = vyše 25 s dopredu – dosť na výpadok WiFi. Hodnoty sú návrh D
//! (#20, 3. 12.); profil krabičky (S3-6, F) ich môže prepísať.

/// Najmenší rozpočet (a predvolený, keď pamäť nevedno zistiť).
pub const NAJMENSI_ROZPOCET: usize = 64 << 20;

/// Rozpočet podľa celkovej pamäte systému v bajtoch.
pub fn rozpocet_podla_pamate(pamat: u64) -> usize {
    const GIB: u64 = 1 << 30;
    if pamat <= GIB + GIB / 4 {
        NAJMENSI_ROZPOCET
    } else if pamat <= 2 * GIB + GIB / 2 {
        128 << 20
    } else {
        256 << 20
    }
}

/// Celková pamäť systému (`MemTotal` z `/proc/meminfo`, Linux a Android); inde `None`.
pub fn pamat_systemu() -> Option<u64> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let t = std::fs::read_to_string("/proc/meminfo").ok()?;
        pamat_z_meminfo(&t)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        None
    }
}

/// `MemTotal:  948304 kB` → bajty.
#[cfg_attr(not(any(target_os = "linux", target_os = "android", test)), allow(dead_code))]
fn pamat_z_meminfo(t: &str) -> Option<u64> {
    let r = t.lines().find_map(|r| r.strip_prefix("MemTotal:"))?;
    let kb: u64 = r.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kb.checked_mul(1024)
}

/// Rozpočet tejto krabičky.
pub fn predvoleny_rozpocet() -> usize {
    pamat_systemu().map_or(NAJMENSI_ROZPOCET, rozpocet_podla_pamate)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn rozpocet_podla_krabicky() {
        // RPi 3 B+: 1 GB, MemTotal po odčítaní pamäte GPU okolo 900 MiB
        assert_eq!(rozpocet_podla_pamate(948_304 * 1024), 64 << 20);
        assert_eq!(rozpocet_podla_pamate(1_900_000 * 1024), 128 << 20);
        assert_eq!(rozpocet_podla_pamate(3_900_000 * 1024), 256 << 20);
        assert_eq!(rozpocet_podla_pamate(0), NAJMENSI_ROZPOCET);
    }

    #[test]
    fn meminfo() {
        let t = "MemTotal:         948304 kB\nMemFree:          500000 kB\n";
        assert_eq!(pamat_z_meminfo(t), Some(948_304 * 1024));
        assert_eq!(pamat_z_meminfo("MemFree: 1 kB\n"), None);
        assert_eq!(pamat_z_meminfo("MemTotal: x kB\n"), None);
        assert!(predvoleny_rozpocet() >= NAJMENSI_ROZPOCET);
    }
}
