//! **Výstup zvuku ALSA** – vlastný zápis do rozhrania jadra Linuxu `/dev/snd/pcmC*D*p` bez knižníc (R226, R229,
//! R261 KLÍČA): štruktúry `snd_pcm_hw_params`, `snd_pcm_sw_params`, `snd_xferi` a čísla ioctl podľa
//! `include/uapi/sound/asound.h`, formáty 16 a 32 bitov a podrámce IEC 60958 (HDMI ovládač vc4 na RPi).
//!
//! Prevzaté z KLÍČA (`sklenik/klic/src/zvuk.rs`, vlastný kód ORCHIDEA) do spoločného balíka, aby ho použilo aj
//! jadro LÝRA v `lyra-mpv` (F8, žiadosť A5 #23 7342815496).

#![allow(clippy::module_name_repetitions)]

use std::ffi::c_ulong;

pub(crate) const fn io(smer: u32, nr: u32, velkost: usize) -> c_ulong {
    ((smer << 30) | ((velkost as u32) << 16) | ((b'A' as u32) << 8) | nr) as c_ulong
}
pub(crate) const PIS: u32 = 1;
pub(crate) const CITAJ: u32 = 2;
pub(crate) const CITAJ_PIS: u32 = 3;

/// Maska parametra (256 bitov).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Maska {
    pub(crate) bity: [u32; 8],
}

/// Interval parametra; príznaky: openmin, openmax, integer, empty (bity 0–3).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Interval {
    pub(crate) min: u32,
    pub(crate) max: u32,
    pub(crate) priznaky: u32,
}

/// `struct snd_pcm_hw_params` (include/uapi/sound/asound.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct HwParams {
    pub(crate) flags: u32,
    pub(crate) masky: [Maska; 3],
    pub(crate) _mres: [Maska; 5],
    pub(crate) intervaly: [Interval; 12],
    pub(crate) _ires: [Interval; 9],
    pub(crate) rmask: u32,
    pub(crate) cmask: u32,
    pub(crate) info: u32,
    pub(crate) msbits: u32,
    pub(crate) rate_num: u32,
    pub(crate) rate_den: u32,
    pub(crate) fifo_size: std::ffi::c_ulong,
    pub(crate) _vyhradene: [u8; 64],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<HwParams>() == 608);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<HwParams>() == 604);

/// `struct snd_xferi`.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Xferi {
    pub(crate) vysledok: std::ffi::c_long,
    pub(crate) buf: *mut std::ffi::c_void,
    pub(crate) ramcov: std::ffi::c_ulong,
}

/// `struct snd_pcm_sw_params` – R229: štart až pri plnom buffri (nie po prvom rámci).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct SwParams {
    pub(crate) tstamp_mode: i32,
    pub(crate) period_step: u32,
    pub(crate) sleep_min: u32,
    pub(crate) avail_min: c_ulong,
    pub(crate) xfer_align: c_ulong,
    pub(crate) start_threshold: c_ulong,
    pub(crate) stop_threshold: c_ulong,
    pub(crate) silence_threshold: c_ulong,
    pub(crate) silence_size: c_ulong,
    pub(crate) boundary: c_ulong,
    pub(crate) proto: u32,
    pub(crate) tstamp_type: u32,
    pub(crate) _vyhradene: [u8; 56],
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(size_of::<SwParams>() == 136);
#[cfg(target_pointer_width = "32")]
const _: () = assert!(size_of::<SwParams>() == 104);

pub(crate) const HW_PARAMS: c_ulong = io(CITAJ_PIS, 0x11, size_of::<HwParams>());
pub(crate) const SW_PARAMS: c_ulong = io(CITAJ_PIS, 0x13, size_of::<SwParams>());
pub(crate) const PREPARE: c_ulong = io(0, 0x40, 0);
pub(crate) const WRITEI: c_ulong = io(PIS, 0x50, size_of::<Xferi>());
pub(crate) const DELAY: c_ulong = io(CITAJ, 0x21, size_of::<std::ffi::c_long>());

// parametre (SNDRV_PCM_HW_PARAM_*)
pub(crate) const P_PRISTUP: usize = 0;
pub(crate) const P_FORMAT: usize = 1;
pub(crate) const P_PODFORMAT: usize = 2;
pub(crate) const P_PRVY_INTERVAL: usize = 8;
pub(crate) const P_KANALY: usize = 10;
pub(crate) const P_TAKT: usize = 11;
pub(crate) const P_PERIODA_CAS: usize = 12;
pub(crate) const P_PERIODA: usize = 13;
pub(crate) const P_BUFFER_CAS: usize = 16;
pub(crate) const P_BUFFER: usize = 17;

pub(crate) const PRISTUP_PREKLADANY: u32 = 3; // RW_INTERLEAVED
/// Formáty (SNDRV_PCM_FORMAT_*).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    S16Le = 2,
    S32Le = 10,
    Iec958 = 18,
}

impl Format {
    pub(crate) fn popis(self) -> &'static str {
        match self {
            Format::S16Le => "16 bitov",
            Format::S32Le => "32 bitov",
            Format::Iec958 => "rámce IEC 60958",
        }
    }
}

pub const TAKT: u32 = 48_000;

/// Parametre zvukovej karty pre `format`, počet kanálov a takt; `casy` = rozsahy periódy a buffra v µs.
pub(crate) fn hw_params_s(
    format: Format,
    kanalov: u32,
    takt: u32,
    casy: Option<((u32, u32), (u32, u32))>,
) -> HwParams {
    let plna = Maska { bity: [u32::MAX; 8] };
    let mut p = HwParams {
        flags: 0,
        masky: [plna; 3],
        _mres: [plna; 5],
        intervaly: [Interval { min: 0, max: u32::MAX, priznaky: 0 }; 12],
        _ires: [Interval { min: 0, max: u32::MAX, priznaky: 0 }; 9],
        rmask: u32::MAX,
        cmask: 0,
        info: 0,
        msbits: 0,
        rate_num: 0,
        rate_den: 0,
        fifo_size: 0,
        _vyhradene: [0; 64],
    };
    let jedna = |bit: u32| {
        let mut m = Maska { bity: [0; 8] };
        m.bity[(bit / 32) as usize] = 1 << (bit % 32);
        m
    };
    p.masky[P_PRISTUP] = jedna(PRISTUP_PREKLADANY);
    p.masky[P_FORMAT] = jedna(format as u32);
    p.masky[P_PODFORMAT] = jedna(0);
    p.intervaly[P_KANALY - P_PRVY_INTERVAL] = Interval { min: kanalov, max: kanalov, priznaky: 0b100 };
    p.intervaly[P_TAKT - P_PRVY_INTERVAL] = Interval { min: takt, max: takt, priznaky: 0b100 };
    if let Some(((pmin, pmax), (bmin, bmax))) = casy {
        p.intervaly[P_PERIODA_CAS - P_PRVY_INTERVAL] = Interval { min: pmin, max: pmax, priznaky: 0 };
        p.intervaly[P_BUFFER_CAS - P_PRVY_INTERVAL] = Interval { min: bmin, max: bmax, priznaky: 0 };
    }
    p
}

/// Stav kanála IEC 60958-3 (spotrebiteľský): lineárne PCM, bez ochrany kopírovania, 48 kHz, 24-bit slovo.
pub fn stav_kanala() -> [u8; 24] {
    let mut c = [0u8; 24];
    c[0] = 0b0000_0100; // spotrebiteľský, zvuk (PCM), kopírovanie povolené, bez predzdôraznenia
    c[1] = 0; // kategória: všeobecná
    c[2] = 0; // zdroj a číslo kanála neuvedené
    c[3] = 0b0000_0010; // vzorkovanie 48 kHz, presnosť taktu úroveň II
    c[4] = 0b0000_1011; // dĺžka slova: najviac 24 bitov, 24 bitov
    c
}

/// Jeden podrámec IEC 60958 (formát ALSA IEC958_SUBFRAME_LE) zo 24-bit vzorky.
pub fn podramec(vzorka24: i32, ramec: usize, pravy: bool, stav: &[u8; 24]) -> u32 {
    let preambula: u32 = match (ramec.is_multiple_of(192), pravy) {
        (_, true) => 0x4,      // W (Y) – pravý kanál
        (true, false) => 0x8,  // B (Z) – začiatok bloku
        (false, false) => 0x2, // M (X)
    };
    let bit_stavu = ((stav[(ramec % 192) / 8] >> (ramec % 8)) & 1) as u32;
    let mut s = preambula | ((vzorka24 as u32 & 0x00FF_FFFF) << 4) | (bit_stavu << 30);
    // parita: bity 4–31 spolu párne
    if !(s >> 4).count_ones().is_multiple_of(2) {
        s |= 1 << 31;
    }
    s
}

/// Výstupné zariadenia PCM (karty zvuku).
pub fn zariadenia() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir("/dev/snd")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|z| {
            let m = z.file_name().to_string_lossy().to_string();
            let karta = m.strip_prefix("pcmC")?.split('D').next()?.to_string();
            m.ends_with('p').then_some((m.clone(), karta))
        })
        .map(|(m, karta)| {
            let meno = std::fs::read_to_string(format!("/proc/asound/card{karta}/id")).unwrap_or_default();
            (m, meno.trim().to_string())
        })
        .collect();
    v.sort();
    v
}

/// R261: chyba „skúsiť znova“ (EAGAIN) pri neblokujúcom zápise.
pub(crate) fn je_skus_znova(e: &std::io::Error) -> bool {
    e.raw_os_error() == Some(11)
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn podramec_iec60958() {
        let st = stav_kanala();
        // začiatok bloku: preambula B, prvý bit stavu kanála (spotrebiteľský = 0)
        let s = podramec(0, 0, false, &st);
        assert_eq!(s & 0xF, 0x8);
        assert_eq!((s >> 30) & 1, 0);
        // pravý kanál: preambula W
        assert_eq!(podramec(0, 0, true, &st) & 0xF, 0x4);
        assert_eq!(podramec(0, 1, false, &st) & 0xF, 0x2);
        // bit 2 stavu kanála (kopírovanie povolené) = 1 v rámci 2
        assert_eq!((podramec(0, 2, false, &st) >> 30) & 1, 1);
        // parita: bity 4–31 párne
        for v in [0, 1, -1, 0x7FFFFF, -0x800000, 12345] {
            for r in 0..200 {
                let s = podramec(v, r, r % 2 == 1, &st);
                assert_eq!((s >> 4).count_ones() % 2, 0, "{v} {r}");
                assert_eq!(((s >> 4) & 0xFF_FFFF) as i32, v & 0xFF_FFFF);
            }
        }
        // 48 kHz a 24 bitov v stave kanála
        assert_eq!(st[3] & 0x0F, 0b0010);
        assert_eq!(st[4] & 0x0F, 0b1011);
    }
}
