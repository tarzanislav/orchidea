//! # Klient hardvérového dekodéra videa V4L2 (stavový dekodér mem2mem)
//!
//! Vlastný klient stavového hardvérového dekodéra videa cez rozhranie jadra Linux V4L2 (Video for Linux 2) –
//! surové volania ioctl, žiadne knižnice. Dekodér v jadre má dve fronty: **OUTPUT** berie komprimovaný tok
//! (H.264, HEVC), **CAPTURE** vracia dekódované snímky NV12 (rovina jasu Y a rovina striedavých Cb/Cr).
//!
//! Postup je podľa špecifikácie jadra „Memory-to-Memory Stateful Video Decoder Interface“
//! (`Documentation/userspace-api/media/v4l/dev-decoder.rst`): najprv tok, dekodér rozoberie hlavičky a ohlási
//! udalosť zmeny zdroja (`V4L2_EVENT_SOURCE_CHANGE`) s rozmermi a počtom snímok, až potom sa pripravia buffre
//! CAPTURE; koniec toku príkazom `V4L2_DEC_CMD_STOP`, posledná snímka nesie `V4L2_BUF_FLAG_LAST`. Rozloženie
//! štruktúr a čísla volaní sú podľa `include/uapi/linux/videodev2.h` pre 64-bitové jadro (aarch64, x86-64).
//!
//! Čo balík dáva:
//! - `najdi` – nájde dekodér medzi `/dev/video*` (zariadenie mem2mem s komprimovanými formátmi na vstupe),
//! - `PrudDekodera` – neblokujúci prúd na prehrávanie: pakety do OUTPUT, snímky z CAPTURE ako dmabuf (obrazovka
//!   KMS ich zobrazí bez kopírovania; `PrudDekodera::exportuj_snimku` dá dmabuf aj pre EGLImage v OpenGL ES),
//! - `skus_s` – skúška dekodéra bit po bite proti čakanému výsledku (`Cakane`).
//!
//! Zmerané s týmto kódom (A6 – prehrávač filmu KLÍČA, 2. 12. 2026): krabička 03 (Raspberry Pi 3 B+,
//! bcm2835-codec) zobrazila 689 zo 694 snímok, krabička 02 (X96, Amlogic S905X3, meson-vdec) 696 zo 703;
//! zahodených snímok 0 na oboch.
//!
//! Používa ho správca systému KLÍČ (`sklenik-klic`) a neskôr aj vlastná náhrada knižnice `libmpv.so.2`
//! v hybridnom obraze (F8). Klient sa prekladá len pre Linux so 64-bitovým jadrom (rozloženie
//! `struct v4l2_buffer` a čísla volaní sú iné na 32-bitových systémoch); inde balík dáva len kódy formátov
//! (`fourcc`, `nazov`). Nebezpečný kód (volania jadra) je len v module `sys`.

#![deny(unsafe_code)]

// volania jadra (ioctl, mmap, poll) – jediné miesto balíka s nebezpečným kódom
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod sys;
// štruktúry a čísla volaní z include/uapi/linux/videodev2.h (64-bitové jadro)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod uapi;
// vyhľadanie dekodéra, fronty a prúd na prehrávanie (A6)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod dekoder;
// skúška dekodéra bit po bite (R165)
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod skuska;

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use dekoder::{
    Dekoder, FormatDekodera, PrudDekodera, RozlozenieNv12, STROP_SNIMOK, STROP_SNIMOK_ZASOBA, SnimkyDekodera,
    UdalostDekodera, Zasoba, najdi, pocet_snimok, rozlozenie_nv12,
};
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
pub use skuska::{Cakane, Porovnanie, Vysledok, VysledokDlhy, ZaKoncom, skus_dlhy, skus_s};

/// Kód formátu (fourcc) zo štyroch znakov.
pub const fn fourcc(k: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*k)
}
/// H.264 (AVC) – prístupové jednotky s počiatočnými kódmi (`V4L2_PIX_FMT_H264`).
pub const H264: u32 = fourcc(b"H264");
/// HEVC (H.265) – prístupové jednotky s počiatočnými kódmi (`V4L2_PIX_FMT_HEVC`).
pub const HEVC: u32 = fourcc(b"HEVC");
/// NV12 v dvoch oddelených rovinách (`V4L2_PIX_FMT_NV12M`).
pub const NV12M: u32 = fourcc(b"NM12");
/// NV12 v jednej rovine (farba hneď za jasom).
pub const NV12: u32 = fourcc(b"NV12");

/// Kód formátu ako text (napr. „H264“, „VP90“).
pub fn nazov(f: u32) -> String {
    f.to_le_bytes().iter().map(|&c| if c.is_ascii_graphic() { c as char } else { '?' }).collect()
}

/// H74 (A, 7. 12. 2026): ovládač, ktorý po novom štarte dekodéra (posun = `STREAMOFF` OUTPUT) potrebuje **všetky
/// buffre snímok vo fronte v poradí indexov**, kým rozoberie prvú sadu parametrov. Zdroj – jadro Linux,
/// `drivers/staging/media/meson/vdec`: `vdec_stop_streaming` pri bežiacom dekodéri vypne firmvér a uvoľní plátna;
/// `amvdec_set_canvases` (volá ho `codec_h264_resume`) priradí plátna firmvéru podľa poradia buffrov vo fronte
/// CAPTURE (`fw_idx_to_vb2_idx[i++] = vb2 index`) a vlákno recyklácie hlási firmvéru voľný buffer **indexom
/// videobuf2** (`codec_h264_recycle` zapíše `buf_idx + 1` do `AV_SCRATCH_7/8`). Chýbajúci (zobrazený) alebo
/// prehádzaný buffer = iné poradie plátien a indexov → firmvér píše do zlých snímok (sivé plochy, zastavenie).
/// bcm2835-codec (RPi) mapuje buffre jednotlivo (MMAL) – poradie nepotrebuje.
pub fn snimky_v_poradi_indexov(ovladac: &str) -> bool {
    ovladac == "meson-vdec"
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kody_formatov_ako_v_jadre() {
        // include/uapi/linux/videodev2.h: v4l2_fourcc(a, b, c, d) = a | b << 8 | c << 16 | d << 24
        assert_eq!(H264, 0x3436_3248);
        assert_eq!(HEVC, 0x4356_4548);
        assert_eq!(NV12M, 0x3231_4D4E);
        assert_eq!(NV12, 0x3231_564E);
        assert_eq!(nazov(H264), "H264");
        assert_eq!(nazov(fourcc(b"VP90")), "VP90");
        assert_eq!(nazov(0x0031_3200), "?21?");
    }

    #[test]
    fn poradie_snimok_len_meson_h74() {
        assert!(snimky_v_poradi_indexov("meson-vdec"));
        assert!(!snimky_v_poradi_indexov("bcm2835-codec"));
        assert!(!snimky_v_poradi_indexov(""));
    }
}
