//! **Hardvérové počítadlá procesora** (`hevc_meranie --citace`): takty, inštrukcie a prístupy do vyrovnávacích
//! pamätí L1D a L2 a na zbernicu za celé dekódovanie – všetky vlákna procesu (počítadlá sa dedia na vlákna
//! vytvorené po spustení). Overuje, či pri viacerých vláknach brzdí pamäť (viac doplnení L2 na obraz, menej
//! inštrukcií na takt) a nie výpočet.
//!
//! `perf_event_open` priamo systémovým volaním (bez knižníc, rovnako ako [`super::profil`]): na aarch64 udalosti
//! PMUv3 (ARM Architecture Reference Manual ARMv8, D7.10 – spoločné udalosti: 0x11 CPU_CYCLES, 0x08
//! INST_RETIRED, 0x04 L1D_CACHE, 0x03 L1D_CACHE_REFILL, 0x16 L2D_CACHE, 0x17 L2D_CACHE_REFILL, 0x19
//! BUS_ACCESS, 0x01 L1I_CACHE_REFILL), na x86-64 všeobecné udalosti jadra (takty, inštrukcie, odkazy a chýbania
//! poslednej úrovne). Počíta sa len používateľský priestor. Ak je udalostí viac než počítadiel, jadro ich strieda
//! a hodnota sa dopočíta podľa podielu času merania (`beh` v %). Kde jadro udalosť nemá, riadok je
//! `CITAC_NEDOSTUPNY`.

// Mimo Linuxu na aarch64 a x86-64 sa počítadlá nespustia – pomocné časti tam ostanú nepoužité.
#![cfg_attr(
    not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))),
    allow(dead_code)
)]

/// Udalosť: meno vo výstupe, typ perf (0 = HARDWARE, 1 = SOFTWARE, 4 = RAW) a konfigurácia. `cas_ulohy_ns`
/// (softvérová TASK_CLOCK, čas procesora všetkých vlákien) funguje aj bez hardvérových počítadiel.
#[derive(Debug, Clone, Copy)]
struct Udalost {
    meno: &'static str,
    typ: u32,
    config: u64,
}

#[cfg(target_arch = "aarch64")]
const UDALOSTI: [Udalost; 9] = [
    Udalost { meno: "cas_ulohy_ns", typ: 1, config: 1 },
    Udalost { meno: "takty", typ: 4, config: 0x11 },
    Udalost { meno: "instrukcie", typ: 4, config: 0x08 },
    Udalost { meno: "l1d_pristupy", typ: 4, config: 0x04 },
    Udalost { meno: "l1d_doplnenia", typ: 4, config: 0x03 },
    Udalost { meno: "l2_pristupy", typ: 4, config: 0x16 },
    Udalost { meno: "l2_doplnenia", typ: 4, config: 0x17 },
    Udalost { meno: "zbernica", typ: 4, config: 0x19 },
    Udalost { meno: "l1i_doplnenia", typ: 4, config: 0x01 },
];

#[cfg(not(target_arch = "aarch64"))]
const UDALOSTI: [Udalost; 5] = [
    Udalost { meno: "cas_ulohy_ns", typ: 1, config: 1 },
    Udalost { meno: "takty", typ: 0, config: 0 },
    Udalost { meno: "instrukcie", typ: 0, config: 1 },
    Udalost { meno: "llc_pristupy", typ: 0, config: 2 },
    Udalost { meno: "llc_chybania", typ: 0, config: 3 },
];

#[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
mod sys {
    #[cfg(target_arch = "aarch64")]
    pub const PERF_EVENT_OPEN: usize = 241;
    #[cfg(target_arch = "aarch64")]
    pub const IOCTL: usize = 29;
    #[cfg(target_arch = "aarch64")]
    pub const READ: usize = 63;
    #[cfg(target_arch = "aarch64")]
    pub const CLOSE: usize = 57;
    #[cfg(target_arch = "x86_64")]
    pub const PERF_EVENT_OPEN: usize = 298;
    #[cfg(target_arch = "x86_64")]
    pub const IOCTL: usize = 16;
    #[cfg(target_arch = "x86_64")]
    pub const READ: usize = 0;
    #[cfg(target_arch = "x86_64")]
    pub const CLOSE: usize = 3;

    pub use crate::profil::sys::volanie;
}

/// Spustené počítadlá (deskriptory udalostí; `None` = udalosť sa nedala otvoriť, s dôvodom).
#[derive(Debug)]
pub struct Citace {
    udalosti: Vec<(&'static str, Result<usize, String>)>,
}

/// Výsledok jednej udalosti.
#[derive(Debug)]
pub struct Hodnota {
    pub meno: &'static str,
    /// dopočítaná hodnota a podiel času, keď udalosť naozaj bežala (%), alebo dôvod nedostupnosti
    pub vysledok: Result<(u64, f64), String>,
}

impl Citace {
    /// Otvorí a zapne všetky udalosti pre toto vlákno a vlákna vytvorené potom. Spúšťa sa pred vytvorením
    /// vlákien dekodéra.
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
    pub fn spusti() -> Citace {
        let udalosti = UDALOSTI
            .iter()
            .map(|u| {
                // perf_event_attr (128 B): typ, veľkosť, config; read_format TOTAL_TIME_ENABLED | RUNNING;
                // príznaky disabled | inherit | exclude_kernel | exclude_hv
                let mut attr = [0u8; 128];
                attr[0..4].copy_from_slice(&u.typ.to_le_bytes());
                attr[4..8].copy_from_slice(&128u32.to_le_bytes());
                attr[8..16].copy_from_slice(&u.config.to_le_bytes());
                attr[32..40].copy_from_slice(&3u64.to_le_bytes());
                attr[40..48].copy_from_slice(&((1u64 << 0) | (1 << 1) | (1 << 5) | (1 << 6)).to_le_bytes());
                // SAFETY: attr je platný perf_event_attr s veľkosťou 128; pid 0, cpu −1, skupina −1, FD_CLOEXEC.
                let fd = unsafe {
                    sys::volanie(
                        sys::PERF_EVENT_OPEN,
                        [attr.as_ptr() as usize, 0, usize::MAX, usize::MAX, 8, 0],
                    )
                };
                if fd < 0 {
                    return (u.meno, Err(format!("perf_event_open_errno_{}", -fd)));
                }
                // SAFETY: PERF_EVENT_IOC_ENABLE nad platnou udalosťou.
                let r = unsafe { sys::volanie(sys::IOCTL, [fd as usize, 0x2400, 0, 0, 0, 0]) };
                if r < 0 {
                    return (u.meno, Err(format!("ioctl_errno_{}", -r)));
                }
                (u.meno, Ok(fd as usize))
            })
            .collect();
        Citace { udalosti }
    }

    #[cfg(not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))))]
    pub fn spusti() -> Citace {
        Citace {
            udalosti: UDALOSTI.iter().map(|u| (u.meno, Err("len_linux_aarch64_x86_64".into()))).collect(),
        }
    }

    /// Prečíta a zatvorí udalosti. Hodnoty vlákien sa do udalosti pripočítajú, až keď vlákno skončí – volá sa
    /// po skončení vlákien dekodéra.
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64")))]
    pub fn zastav(self) -> Vec<Hodnota> {
        self.udalosti
            .into_iter()
            .map(|(meno, fd)| {
                let vysledok = fd.and_then(|fd| {
                    // read: hodnota, time_enabled, time_running
                    let mut buf = [0u64; 3];
                    // SAFETY: read do vlastného poľa 24 B; potom close platného deskriptora.
                    let n = unsafe {
                        let n = sys::volanie(sys::READ, [fd, buf.as_mut_ptr() as usize, 24, 0, 0, 0]);
                        sys::volanie(sys::CLOSE, [fd, 0, 0, 0, 0, 0]);
                        n
                    };
                    if n != 24 {
                        return Err(format!("read_{n}"));
                    }
                    let [hodnota, zapnute, bezalo] = buf;
                    if bezalo == 0 {
                        return Err("nebezala".into());
                    }
                    let podiel = bezalo as f64 / zapnute.max(1) as f64;
                    Ok(((hodnota as f64 / podiel) as u64, 100.0 * podiel))
                });
                Hodnota { meno, vysledok }
            })
            .collect()
    }

    #[cfg(not(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "x86_64"))))]
    pub fn zastav(self) -> Vec<Hodnota> {
        self.udalosti.into_iter().map(|(meno, fd)| Hodnota { meno, vysledok: fd.map(|_| (0, 0.0)) }).collect()
    }
}
