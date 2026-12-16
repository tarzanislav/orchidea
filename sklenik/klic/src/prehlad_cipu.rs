//! **H281 (A, 16. 12. 2026) – prehľad úsporných stavov čipu S905X3 (len čítanie), riadok `CHLAD_CIP`.**
//!
//! Teplo filmu na 02 X96 Max Plus je mimo procesora (model H133: ~0,95 W) – v obvode obrazu VPU, dekodéri, pamäti
//! a perifériách. Hlavné jadro Linux 6.18 pritom necháva zapnuté časti čipu, ktoré ORCHIDEA nikdy nepoužije:
//!
//! - **Pamäte SRAM obvodu obrazu** – ovládač napájania `meson-ee-pwrc` pri zapnutí domény VPU zapne *všetky*
//!   pamäte (registre `HHI_VPU_MEM_PD_REG0–4` na 0) a domény VPU zapnutej zavádzačom sa už nedotkne
//!   (`GENPD_FLAG_ALWAYS_ON`). Výrobca (jadro Amlogic 4.9, `vpu_ctrl.h`, tabuľka `vpu_mem_pd_sm1`) vypína pamäte
//!   každého bloku zvlášť, keď ho nepoužíva (Dolby Vision, odstraňovač prekladania DI, VD2, OSD3/4, TCON …).
//! - **Brány taktov periférií** – všetky brány `HHI_GCLK_MPEG0/1/2/OTHER` majú v hlavnom jadre príznak
//!   `CLK_IGNORE_UNUSED`, takže čo zavádzač zapol, ostane zapnuté (SPI, MIPI DSI, PCIe, GE2D, analógový výstup …).
//!
//! Tento modul nič nemení – raz pri štarte prečíta registre HHI z `debugfs` (regmap systémového radiča
//! `system-controller@…ff63c000`) a zapíše, čo z nepoužitého je zapnuté. Je to **[F] podklad** pre vlastný
//! ovládač jadra (H281: `sklenik_vpu` – `pamat_vypnuta`), ktorý pamäte nepoužitých blokov vypne s poistkou a pri
//! nočnom tepelnom pokuse ([`crate::nocny_pokus`]) zmeria účinok.
//!
//! Zdroje: Linux 6.18 `drivers/pmdomain/amlogic/meson-ee-pwrc.c`, `drivers/clk/meson/g12a.c`,
//! `drivers/gpu/drm/meson/meson_venc.c`; jadro Amlogic 4.9 `drivers/amlogic/media/common/vpu/vpu_ctrl.h`
//! (`vpu_mem_pd_sm1`) – len ako popis registrov, kód je vlastný.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Registre HHI (posun v bajtoch od 0xff63c000).
pub const HHI_MEM_PD_REG0: u32 = 0x40 << 2;
pub const HHI_VPU_MEM_PD_REG0: u32 = 0x41 << 2;
pub const HHI_VPU_MEM_PD_REG1: u32 = 0x42 << 2;
pub const HHI_VPU_MEM_PD_REG3: u32 = 0x43 << 2;
pub const HHI_VPU_MEM_PD_REG4: u32 = 0x44 << 2;
pub const HHI_VPU_MEM_PD_REG2: u32 = 0x4d << 2;
pub const HHI_GCLK_MPEG0: u32 = 0x140;
pub const HHI_GCLK_MPEG1: u32 = 0x144;
pub const HHI_GCLK_MPEG2: u32 = 0x148;
pub const HHI_GCLK_OTHER: u32 = 0x150;
pub const HHI_VDAC_CNTL0: u32 = 0x2ec;
pub const HHI_VDAC_CNTL1: u32 = 0x2f0;

/// Registre, ktoré riadok `CHLAD_CIP` vypíše aj surovo (pre rozbor bez ďalšej verzie).
pub const VYPISANE: [u32; 12] = [
    HHI_MEM_PD_REG0,
    HHI_VPU_MEM_PD_REG0,
    HHI_VPU_MEM_PD_REG1,
    HHI_VPU_MEM_PD_REG3,
    HHI_VPU_MEM_PD_REG4,
    HHI_VPU_MEM_PD_REG2,
    HHI_GCLK_MPEG0,
    HHI_GCLK_MPEG1,
    HHI_GCLK_MPEG2,
    HHI_GCLK_OTHER,
    HHI_VDAC_CNTL0,
    HHI_VDAC_CNTL1,
];

/// Blok obvodu obrazu, ktorý ORCHIDEA nepoužíva: (meno, register, prvý bit, počet bitov). Pole bitov = 1 → pamäť
/// vypnutá (tak ich vypína `meson-ee-pwrc` aj výrobca). Používané bloky (OSD1, VD1, škálovače, VENCP pre HDMI,
/// RDMA, arbiter) tu **nie sú**; nejasné (OSD2, SRSCL, SHARP, DS, VENCI pre analógový výstup) tiež nie.
pub const NEPOUZITE_VPU: [(&str, u32, u32, u32); 30] = [
    ("vd2", HHI_VPU_MEM_PD_REG0, 6, 2),
    ("vdin0", HHI_VPU_MEM_PD_REG0, 16, 2),
    ("vdin1", HHI_VPU_MEM_PD_REG0, 18, 2),
    ("afbc_dec1", HHI_VPU_MEM_PD_REG0, 22, 2),
    ("di_scale", HHI_VPU_MEM_PD_REG0, 24, 2),
    ("di_pre", HHI_VPU_MEM_PD_REG0, 26, 2),
    ("di_post", HHI_VPU_MEM_PD_REG0, 28, 2),
    ("viu2", HHI_VPU_MEM_PD_REG1, 0, 4),
    ("vkstone", HHI_VPU_MEM_PD_REG1, 4, 2),
    ("dolby_core3", HHI_VPU_MEM_PD_REG1, 6, 2),
    ("dolby1a", HHI_VPU_MEM_PD_REG1, 8, 2),
    ("dolby2", HHI_VPU_MEM_PD_REG1, 10, 2),
    ("afbc_dec", HHI_VPU_MEM_PD_REG1, 16, 2),
    ("vd2_scale", HHI_VPU_MEM_PD_REG1, 18, 2),
    ("vencl", HHI_VPU_MEM_PD_REG1, 22, 2),
    ("lc_stts", HHI_VPU_MEM_PD_REG1, 26, 2),
    ("ldim_stts", HHI_VPU_MEM_PD_REG1, 28, 2),
    ("vd2_osd2_scale", HHI_VPU_MEM_PD_REG1, 30, 2),
    ("viu_wm", HHI_VPU_MEM_PD_REG2, 0, 2),
    ("tcon", HHI_VPU_MEM_PD_REG2, 2, 2),
    ("osd3", HHI_VPU_MEM_PD_REG2, 4, 2),
    ("osd4", HHI_VPU_MEM_PD_REG2, 6, 2),
    ("mali_afbcd", HHI_VPU_MEM_PD_REG2, 8, 2),
    ("osd_bld34", HHI_VPU_MEM_PD_REG2, 12, 2),
    ("prime_dolby_ram", HHI_VPU_MEM_PD_REG2, 14, 2),
    ("vd2_ofifo", HHI_VPU_MEM_PD_REG2, 16, 2),
    ("lut3d", HHI_VPU_MEM_PD_REG2, 20, 2),
    ("viu2_b", HHI_VPU_MEM_PD_REG2, 22, 2),
    ("tcon_ram", HHI_VPU_MEM_PD_REG3, 0, 32),
    ("axi_wr", HHI_VPU_MEM_PD_REG4, 0, 4),
];

/// Pamäte mimo VPU v `HHI_MEM_PD_REG0` (SM1, `meson-ee-pwrc`): (meno, prvý bit, počet bitov); 1 = vypnuté.
pub const PAMATE_PD0: [(&str, u32, u32); 5] =
    [("usb", 30, 2), ("pcie", 26, 4), ("ge2d", 18, 8), ("audio", 4, 2), ("eth", 2, 2)];

/// Brány taktov periférií, ktoré ORCHIDEA na X96 Max Plus a Odroid C4 nepoužíva (Linux 6.18 `g12a.c`):
/// (meno, register, bit); bit 1 = takt beží.
pub const NEPOUZITE_BRANY: [(&str, u32, u32); 22] = [
    ("mipi_dsi_host", HHI_GCLK_MPEG0, 3),
    ("spicc0", HHI_GCLK_MPEG0, 8),
    ("spicc1", HHI_GCLK_MPEG0, 14),
    ("mipi_dsi_phy", HHI_GCLK_MPEG0, 20),
    ("sdio_wifi", HHI_GCLK_MPEG0, 24),
    ("emmc_android", HHI_GCLK_MPEG0, 26),
    ("audio_codec", HHI_GCLK_MPEG0, 28),
    ("demux", HHI_GCLK_MPEG1, 4),
    ("uart1", HHI_GCLK_MPEG1, 16),
    ("ge2d", HHI_GCLK_MPEG1, 20),
    ("pcie_comb", HHI_GCLK_MPEG1, 24),
    ("pcie_phy", HHI_GCLK_MPEG1, 27),
    ("bt656", HHI_GCLK_MPEG2, 6),
    ("uart2", HHI_GCLK_MPEG2, 15),
    ("venci0", HHI_GCLK_OTHER, 1),
    ("venci1", HHI_GCLK_OTHER, 2),
    ("venct0", HHI_GCLK_OTHER, 5),
    ("venct1", HHI_GCLK_OTHER, 6),
    ("enci", HHI_GCLK_OTHER, 8),
    ("dac_clk", HHI_GCLK_OTHER, 10),
    ("enc480p", HHI_GCLK_OTHER, 20),
    ("vencl", HHI_GCLK_OTHER, 25),
];

/// Prečíta výpis `registers` z debugfs regmap (`"2ec: 00906001"` po riadkoch).
pub fn registre(text: &str) -> BTreeMap<u32, u32> {
    text.lines()
        .filter_map(|r| {
            let (a, h) = r.split_once(':')?;
            Some((u32::from_str_radix(a.trim(), 16).ok()?, u32::from_str_radix(h.trim(), 16).ok()?))
        })
        .collect()
}

fn pole(hodnota: u32, bit: u32, sirka: u32) -> u32 {
    let maska = if sirka >= 32 { u32::MAX } else { (1u32 << sirka) - 1 };
    (hodnota >> bit) & maska
}

/// Výsledok prehľadu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prehlad {
    /// Nepoužité bloky VPU, ktorých pamäť je zapnutá (aspoň jeden bit poľa 0).
    pub vpu_zapnute: Vec<&'static str>,
    /// Koľko nepoužitých blokov VPU sa dalo overiť (register bol vo výpise).
    pub vpu_overene: usize,
    /// Pamäte mimo VPU: (meno, vypnutá).
    pub pd0: Vec<(&'static str, bool)>,
    /// Nepoužité brány taktov, ktoré bežia.
    pub brany_zapnute: Vec<&'static str>,
    pub brany_overene: usize,
    /// Analógový výstup (VDAC): `Some(true)` zapnutý, `Some(false)` vypnutý, `None` neznámy.
    pub vdac: Option<bool>,
}

/// Rozbor registrov HHI.
pub fn rozbor(r: &BTreeMap<u32, u32>) -> Prehlad {
    let mut p = Prehlad {
        vpu_zapnute: Vec::new(),
        vpu_overene: 0,
        pd0: Vec::new(),
        brany_zapnute: Vec::new(),
        brany_overene: 0,
        vdac: None,
    };
    for (meno, reg, bit, sirka) in NEPOUZITE_VPU {
        if let Some(&h) = r.get(&reg) {
            p.vpu_overene += 1;
            let plne = if sirka >= 32 { u32::MAX } else { (1u32 << sirka) - 1 };
            if pole(h, bit, sirka) != plne {
                p.vpu_zapnute.push(meno);
            }
        }
    }
    if let Some(&h) = r.get(&HHI_MEM_PD_REG0) {
        for (meno, bit, sirka) in PAMATE_PD0 {
            p.pd0.push((meno, pole(h, bit, sirka) == (1u32 << sirka) - 1));
        }
    }
    for (meno, reg, bit) in NEPOUZITE_BRANY {
        if let Some(&h) = r.get(&reg) {
            p.brany_overene += 1;
            if pole(h, bit, 1) == 1 {
                p.brany_zapnute.push(meno);
            }
        }
    }
    // meson_venc_init: vypnutý = CNTL0 0, CNTL1 bit 3 (8); zapnutý (analógový výstup) = CNTL0 bit 0
    p.vdac = match (r.get(&HHI_VDAC_CNTL0), r.get(&HHI_VDAC_CNTL1)) {
        (Some(&c0), _) if c0 & 1 == 1 => Some(true),
        (Some(&c0), Some(&c1)) if c0 & 1 == 0 && c1 & 8 != 0 => Some(false),
        _ => None,
    };
    p
}

/// Riadok do denníka (aj zberaču).
pub fn riadok(p: &Prehlad, r: &BTreeMap<u32, u32>) -> String {
    let zoznam = |v: &[&str]| if v.is_empty() { "-".to_string() } else { v.join(",") };
    let pd0: Vec<String> =
        p.pd0.iter().map(|(m, vyp)| format!("{m}:{}", if *vyp { "vyp" } else { "zap" })).collect();
    let surove: Vec<String> =
        VYPISANE.iter().filter_map(|a| r.get(a).map(|h| format!("{a:x}={h:08x}"))).collect();
    format!(
        "CHLAD_CIP vpu_pamat_nepouzite_zapnute={}/{} [{}] pamate={} brany_nepouzite_zapnute={}/{} [{}] vdac={} \
         reg={} (H281, len čítanie)",
        p.vpu_zapnute.len(),
        p.vpu_overene,
        zoznam(&p.vpu_zapnute),
        if pd0.is_empty() { "-".to_string() } else { pd0.join(",") },
        p.brany_zapnute.len(),
        p.brany_overene,
        zoznam(&p.brany_zapnute),
        match p.vdac {
            Some(true) => "zapnuty",
            Some(false) => "vypnuty",
            None => "?",
        },
        if surove.is_empty() { "-".to_string() } else { surove.join(",") }
    )
}

/// Súbor `registers` regmapu systémového radiča HHI (`…ff63c000…`) v `debugfs`.
pub fn subor_hhi(koren_regmap: &Path) -> Option<PathBuf> {
    let mut d: Vec<PathBuf> = std::fs::read_dir(koren_regmap).ok()?.flatten().map(|z| z.path()).collect();
    d.sort();
    d.into_iter()
        .find(|p| p.file_name().is_some_and(|m| m.to_string_lossy().contains("ff63c000")))
        .map(|p| p.join("registers"))
        .filter(|p| p.exists())
}

/// Je to čip S905X3 (`amlogic,sm1` v `/proc/device-tree/compatible`)?
pub fn je_sm1(compatible: &[u8]) -> bool {
    compatible.split(|&b| b == 0).any(|x| x == b"amlogic,sm1")
}

/// Celý prehľad: `None`, keď to nie je S905X3 alebo debugfs regmap HHI chýba.
pub fn zisti(compatible: &[u8], koren_regmap: &Path) -> Option<String> {
    if !je_sm1(compatible) {
        return None;
    }
    let text = std::fs::read_to_string(subor_hhi(koren_regmap)?).ok()?;
    let r = registre(&text);
    (!r.is_empty()).then(|| riadok(&rozbor(&r), &r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vypis(par: &[(u32, u32)]) -> String {
        par.iter().map(|(a, h)| format!("{a:03x}: {h:08x}\n")).collect()
    }

    #[test]
    fn h281_vsetko_zapnute_po_zavadzaci() {
        // zavádzač zapol všetky pamäte VPU (0), brány MPEG/OTHER všetky 1, VDAC vypnutý podľa meson_venc_init
        let r = registre(&vypis(&[
            (HHI_MEM_PD_REG0, 0x0000_0000),
            (HHI_VPU_MEM_PD_REG0, 0),
            (HHI_VPU_MEM_PD_REG1, 0),
            (HHI_VPU_MEM_PD_REG2, 0),
            (HHI_VPU_MEM_PD_REG3, 0),
            (HHI_VPU_MEM_PD_REG4, 0),
            (HHI_GCLK_MPEG0, 0xffff_ffff),
            (HHI_GCLK_MPEG1, 0xffff_ffff),
            (HHI_GCLK_MPEG2, 0xffff_ffff),
            (HHI_GCLK_OTHER, 0xffff_ffff),
            (HHI_VDAC_CNTL0, 0),
            (HHI_VDAC_CNTL1, 8),
        ]));
        let p = rozbor(&r);
        assert_eq!((p.vpu_zapnute.len(), p.vpu_overene), (30, 30));
        assert_eq!((p.brany_zapnute.len(), p.brany_overene), (22, 22));
        assert_eq!(p.vdac, Some(false));
        assert!(p.pd0.iter().all(|(_, vyp)| !vyp));
        let t = riadok(&p, &r);
        assert!(t.starts_with("CHLAD_CIP vpu_pamat_nepouzite_zapnute=30/30 [vd2,vdin0,"), "{t}");
        assert!(t.contains(" vdac=vypnuty reg=100=00000000,104=00000000,"), "{t}");
        assert!(t.contains("2f0=00000008 (H281"), "{t}");
    }

    #[test]
    fn h281_vypnute_bloky_a_analogovy_vystup() {
        // výrobca: Dolby, DI a VD2 vypnuté (pole 0b11), PCIe a GE2D vypnuté, VDAC zapnutý (CVBS)
        let reg0 = (0b11 << 6) | (0b11 << 24) | (0b11 << 26) | (0b11 << 28);
        let reg1 = (0b11 << 6) | (0b11 << 8) | (0b11 << 10);
        let pd0 = (0xf << 26) | (0xff << 18);
        let r = registre(&vypis(&[
            (HHI_MEM_PD_REG0, pd0),
            (HHI_VPU_MEM_PD_REG0, reg0),
            (HHI_VPU_MEM_PD_REG1, reg1),
            (HHI_GCLK_MPEG0, 0),
            (HHI_VDAC_CNTL0, 0x0090_6001),
            (HHI_VDAC_CNTL1, 0),
        ]));
        let p = rozbor(&r);
        for m in ["vd2", "di_scale", "di_pre", "di_post", "dolby_core3", "dolby1a", "dolby2"] {
            assert!(!p.vpu_zapnute.contains(&m), "{m}");
        }
        assert!(p.vpu_zapnute.contains(&"vdin0"));
        // REG2–4 chýbajú vo výpise → overené len bloky z REG0 a REG1
        assert_eq!(p.vpu_overene, 18);
        assert_eq!(
            p.pd0,
            vec![("usb", false), ("pcie", true), ("ge2d", true), ("audio", false), ("eth", false)]
        );
        assert_eq!((p.brany_zapnute.len(), p.brany_overene), (0, 7));
        assert_eq!(p.vdac, Some(true));
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá dočasný priečinok")]
    fn h281_cip_a_subor_regmap() {
        assert!(je_sm1(b"amediatech,x96-air-gbit\0amlogic,sm1\0"));
        assert!(!je_sm1(b"raspberrypi,4-model-b\0brcm,bcm2711\0"));
        assert!(!je_sm1(b"amlogic,sm1x\0"));
        let k = std::env::temp_dir().join(format!("h281-regmap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&k);
        std::fs::create_dir_all(k.join("ff800000.sys-ctrl")).unwrap();
        assert_eq!(zisti(b"amlogic,sm1\0", &k), None);
        let d = k.join("dummy-system-controller@0x00000000ff63c000");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("registers"), vypis(&[(HHI_VDAC_CNTL0, 0), (HHI_VDAC_CNTL1, 8)])).unwrap();
        assert_eq!(subor_hhi(&k), Some(d.join("registers")));
        let t = zisti(b"amlogic,sm1\0", &k).unwrap();
        assert!(t.contains(
            "vpu_pamat_nepouzite_zapnute=0/0 [-] pamate=- brany_nepouzite_zapnute=0/0 [-] vdac=vypnuty"
        ));
        assert_eq!(zisti(b"brcm,bcm2711\0", &k), None);
        // zlé riadky sa vynechajú
        assert_eq!(
            registre("xyz\n10: zz\n2ec: 00000001\n").into_iter().collect::<Vec<_>>(),
            vec![(0x2ec, 1)]
        );
        let _ = std::fs::remove_dir_all(&k);
    }
}
