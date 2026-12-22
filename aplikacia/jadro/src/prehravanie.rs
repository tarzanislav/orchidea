//! **Prehrávanie – kostra rozhrania** (H368, prvý krok). Zatiaľ sa nič neprehráva: titul zo S3 ukáže oznam
//! „pripravujeme“. Tu je dohodnuté rozhranie medzi jadrom a hostiteľom, aby ďalší krok nemenil okno ani obrazovky:
//!
//! ```text
//! S3: plán prehrávania (lyra_s3::Klient::plan) ─▶ priamy prúd (HTTP Range) alebo HLS ─▶ lyra-prud (sieť, vyrovnávanie)
//! IPTV: adresa prúdu (lyra_iptv::TajnaAdresa) ─▶ MPEG-TS / HLS                         │
//!                                                                                      ▼
//!                      kontajner orchidea-media (Matroska, MP4, MPEG-TS) ─▶ dekodéry v softvéri:
//!                      h264-dekoder · hevc-dekoder (Main 8-bit) · aac-dekoder · zvuk orchidea-media
//!                                         │ snímky YUV → RGB                    │ vzorky PCM
//!                                         ▼                                     ▼
//!                               [`VystupObrazu`] (okno: GDI,             [`VystupZvuku`] (Windows: WASAPI –
//!                               neskôr Direct3D 11 s prevodom farieb)    vlastné volania COM, ďalší krok)
//! ```
//!
//! Hodiny prehrávania sú zo zvuku ([`VystupZvuku::oneskorenie_us`]) – rovnako ako LÝRA na krabičke (A7).

/// Kodek prúdu (na rozhodnutie, či ho aplikácia vie dekódovať v softvéri).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kodek {
    H264,
    Hevc,
    Aac,
    Iny(String),
}

impl Kodek {
    /// Kodek z mena v pláne servera (`h264`, `avc`, `hevc`, `h265`, `aac`, …).
    pub fn z_mena(m: &str) -> Kodek {
        match m.trim().to_ascii_lowercase().as_str() {
            "h264" | "avc" | "avc1" => Kodek::H264,
            "hevc" | "h265" | "hvc1" | "hev1" => Kodek::Hevc,
            "aac" | "mp4a" => Kodek::Aac,
            ine => Kodek::Iny(ine.to_string()),
        }
    }

    /// Vlastný softvérový dekodér v repozitári je (prvá verzia Windows: H.264, HEVC Main 8-bit, AAC-LC).
    pub fn vlastny_dekoder(&self) -> bool {
        !matches!(self, Kodek::Iny(_))
    }
}

/// Výstup obrazu hostiteľa: snímka 0xRRGGBB v čase prúdu.
pub trait VystupObrazu {
    fn snimka(&mut self, sirka: usize, vyska: usize, body: &[u32], cas_us: i64);
}

/// Výstup zvuku hostiteľa (Windows: WASAPI zdieľaný režim, 48 kHz, float).
pub trait VystupZvuku {
    fn vzorkovanie(&self) -> u32;
    fn kanaly(&self) -> u16;
    /// Zapíše prekladané vzorky; vráti, koľko rámcov prijal (zvyšok neskôr – nikdy neblokuje okno).
    fn zapis(&mut self, vzorky: &[f32]) -> usize;
    /// Oneskorenie od zápisu po reproduktor – hodiny prehrávania.
    fn oneskorenie_us(&self) -> i64;
}

/// Stav prehrávania v aplikácii.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum StavPrehravania {
    #[default]
    Nic,
    /// titul vybraný – prehrávanie ešte nie je (oznam „pripravujeme“)
    Pripravujem { id: String },
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn kodeky() {
        assert_eq!(Kodek::z_mena("HEVC"), Kodek::Hevc);
        assert_eq!(Kodek::z_mena("avc1"), Kodek::H264);
        assert!(Kodek::z_mena("aac").vlastny_dekoder());
        assert!(!Kodek::z_mena("av1").vlastny_dekoder());
    }
}
