//! Zistenie inštrukcií AES a polynomického násobenia za behu (H56) – raz za proces.
//!
//! - **aarch64 (Linux):** pomocný vektor jadra (auxiliary vector) z `/proc/self/auxv` – dvojice (typ, hodnota)
//!   po 8 B, koniec AT_NULL; AT_HWCAP = 16, HWCAP_AES = 1 ≪ 3, HWCAP_PMULL = 1 ≪ 4 (Linux
//!   `include/uapi/linux/auxvec.h`, `arch/arm64/include/uapi/asm/hwcap.h`; význam: Documentation/arch/arm64/
//!   elf_hwcaps.rst – HWCAP_AES ⇔ ID_AA64ISAR0_EL1.AES ≥ 0b0001, HWCAP_PMULL ⇔ AES == 0b0010). Ak sa súbor nedá
//!   prečítať (napr. ešte nie je pripojené /proc), rozhodne makro štandardnej knižnice
//!   `is_aarch64_feature_detected!("aes")` (to isté AT_HWCAP cez getauxval).
//! - **aarch64 inde** (macOS v CI): `is_aarch64_feature_detected!("aes")`.
//! - **x86-64:** `is_x86_feature_detected!("aes")` a `("pclmulqdq")` (štandardná knižnica, CPUID).
//! - inde (32-bitové ARM, WASM): softvér.
//! - **H302:** `ORCHIDEA_VYZADUJ_AES=soft` softvérovú cestu aj **vynúti** (CI v QEMU `-cpu cortex-a53`, ktorý AES má,
//!   kým RPi 3 a 400 ho nemajú – cesta bez AES sa tak skúša aj na emulovanej doske). Ostatné hodnoty len overujú.

use super::Cesta;
use std::sync::atomic::{AtomicU8, Ordering};

/// AT_HWCAP (Linux `include/uapi/linux/auxvec.h`).
const AT_HWCAP: u64 = 16;
/// HWCAP_AES a HWCAP_PMULL (Linux `arch/arm64/include/uapi/asm/hwcap.h`).
const HWCAP_AES: u64 = 1 << 3;
const HWCAP_PMULL: u64 = 1 << 4;

/// Hodnota AT_HWCAP z obsahu `/proc/self/auxv` 64-bitového procesu (little-endian).
#[cfg_attr(
    not(all(target_arch = "aarch64", any(target_os = "linux", target_os = "android"))),
    allow(dead_code)
)]
pub(super) fn hwcap_z_auxv(auxv: &[u8]) -> Option<u64> {
    for par in auxv.chunks_exact(16) {
        let typ = u64::from_le_bytes(par[..8].try_into().ok()?);
        let hodnota = u64::from_le_bytes(par[8..].try_into().ok()?);
        match typ {
            0 => return None,
            AT_HWCAP => return Some(hodnota),
            _ => {}
        }
    }
    None
}

/// Má jadro hlásené AES aj PMULL?
#[cfg_attr(
    not(all(target_arch = "aarch64", any(target_os = "linux", target_os = "android"))),
    allow(dead_code)
)]
pub(super) fn arm_aes_pmull(hwcap: u64) -> bool {
    hwcap & (HWCAP_AES | HWCAP_PMULL) == HWCAP_AES | HWCAP_PMULL
}

/// H302: hodnota premennej `ORCHIDEA_VYZADUJ_AES` vynúti softvérovú cestu?
fn vynutena_softver(v: Option<&str>) -> bool {
    v.is_some_and(|v| v.trim().eq_ignore_ascii_case("soft"))
}

fn zisti() -> Cesta {
    if vynutena_softver(std::env::var("ORCHIDEA_VYZADUJ_AES").ok().as_deref()) {
        return Cesta::Softver;
    }
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("aes") && std::arch::is_x86_feature_detected!("pclmulqdq") {
            return Cesta::X86;
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let ma = match std::fs::read("/proc/self/auxv").ok().and_then(|a| hwcap_z_auxv(&a)) {
            Some(h) => arm_aes_pmull(h),
            None => std::arch::is_aarch64_feature_detected!("aes"),
        };
        // iné systémy (macOS v CI): makro štandardnej knižnice („aes“ = FEAT_AES aj FEAT_PMULL)
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let ma = std::arch::is_aarch64_feature_detected!("aes");
        if ma {
            return Cesta::Arm;
        }
    }
    Cesta::Softver
}

/// Najrýchlejšia cesta tohto procesora (zistená pri prvom volaní, potom z pamäte).
pub(super) fn zistena() -> Cesta {
    static ZISTENA: AtomicU8 = AtomicU8::new(0);
    match ZISTENA.load(Ordering::Relaxed) {
        1 => Cesta::Softver,
        2 => Cesta::Arm,
        3 => Cesta::X86,
        _ => {
            let c = zisti();
            let n = match c {
                Cesta::Softver => 1,
                Cesta::Arm => 2,
                Cesta::X86 => 3,
            };
            ZISTENA.store(n, Ordering::Relaxed);
            c
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    /// H302: len `soft` (bez ohľadu na veľkosť písmen a medzery) vynúti softvér; `arm`, `x86` a prázdna nie.
    #[test]
    fn vynutena_softverova_cesta() {
        assert!(vynutena_softver(Some("soft")) && vynutena_softver(Some(" SOFT ")));
        assert!(!vynutena_softver(Some("arm")) && !vynutena_softver(Some("")) && !vynutena_softver(None));
    }

    #[test]
    fn hwcap_z_pomocneho_vektora() {
        let mut a = Vec::new();
        for (t, v) in [(6u64, 4096u64), (AT_HWCAP, 0x8ff), (26, 0), (0, 0)] {
            a.extend_from_slice(&t.to_le_bytes());
            a.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(hwcap_z_auxv(&a), Some(0x8ff));
        assert!(arm_aes_pmull(0x8ff), "Cortex-A55/A76: fp asimd evtstrm aes pmull sha1 sha2 crc32 …");
        assert!(!arm_aes_pmull(0x7), "BCM2837/BCM2711: fp asimd evtstrm – bez aes a pmull");
        assert!(!arm_aes_pmull(HWCAP_AES), "AES bez PMULL nestačí (GHASH)");
        assert_eq!(hwcap_z_auxv(&a[32..]), None, "AT_NULL pred AT_HWCAP");
        assert_eq!(hwcap_z_auxv(&[]), None);
    }

    /// Na aarch64 Linux musí vlastné čítanie súhlasiť s makrom štandardnej knižnice.
    #[cfg(all(target_arch = "aarch64", target_os = "linux"))]
    #[test]
    fn auxv_suhlasi_so_standardnou_kniznicou() {
        if let Some(h) = std::fs::read("/proc/self/auxv").ok().and_then(|a| hwcap_z_auxv(&a)) {
            assert_eq!(arm_aes_pmull(h), std::arch::is_aarch64_feature_detected!("aes"));
        }
    }
}
