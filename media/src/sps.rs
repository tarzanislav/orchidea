//! **Rozmery a snímková frekvencia z elementárneho toku videa** – pre MPEG-TS (a ďalšie kontajnery bez týchto
//! údajov v hlavičke): sada parametrov sekvencie H.264 (ITU-T H.264 §7.3.2.1.1, VUI príloha E.1.1), HEVC
//! (ITU-T H.265 §7.3.2.2, §7.3.3 profile_tier_level, §7.3.4 scaling_list_data, §7.3.7 st_ref_pic_set, VUI E.2.1)
//! a hlavička sekvencie MPEG-2 (ITU-T H.262 §6.2.2.1, tabuľka 6-4). Žiadosť A5 (#23 7342815496, bod 2): LÝRA pozná
//! rozmery a frekvenciu videa už pred dekodérom (ako mpv `video-params`, `container-fps`).
//!
//! Číta sa len to, čo treba (rozmery s orezaním okna, frekvencia z časovania VUI); čokoľvek mimo rozsahu → `None`,
//! nikdy pád (údaje sú zo súboru).

use crate::stopa::{Kodek, ParametreVidea};
use orchidea_jadro::Zlomok;

/// Z VUI: pomer strán vzorky a snímková frekvencia.
type Vui = (Option<(u32, u32)>, Option<Zlomok>);

/// Čítačka bitov RBSP (po odstránení bajtov proti emulácii `00 00 03`).
struct Rbsp {
    d: Vec<u8>,
    p: usize,
}

impl Rbsp {
    /// Telo jednotky NAL bez hlavičky (`hlavicka` bajtov) a bez bajtov proti emulácii.
    fn z_nal(nal: &[u8], hlavicka: usize) -> Rbsp {
        let mut d = Vec::with_capacity(nal.len());
        let mut nul = 0;
        for &b in nal.iter().skip(hlavicka) {
            if nul >= 2 && b == 3 {
                nul = 0;
                continue;
            }
            nul = if b == 0 { nul + 1 } else { 0 };
            d.push(b);
        }
        Rbsp { d, p: 0 }
    }

    fn u(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let b = *self.d.get(self.p / 8)?;
            v = (v << 1) | ((b >> (7 - self.p % 8)) & 1) as u32;
            self.p += 1;
        }
        Some(v)
    }

    fn bit(&mut self) -> Option<bool> {
        Some(self.u(1)? == 1)
    }

    fn preskoc(&mut self, n: usize) -> Option<()> {
        (self.p + n <= self.d.len() * 8).then(|| self.p += n)
    }

    /// ue(v) – exponenciálny Golomb bez znamienka (najviac 31 núl).
    fn ue(&mut self) -> Option<u32> {
        let mut nuly = 0;
        while !self.bit()? {
            nuly += 1;
            if nuly > 31 {
                return None;
            }
        }
        let zvysok = self.u(nuly)? as u64;
        u32::try_from((1u64 << nuly) - 1 + zvysok).ok()
    }

    /// se(v) – so znamienkom.
    fn se(&mut self) -> Option<i32> {
        let k = self.ue()? as i64;
        Some(if k % 2 == 1 { (k + 1) / 2 } else { -(k / 2) } as i32)
    }
}

/// Jednotky NAL toku Annex B (bez počiatočných kódov).
pub(crate) fn jednotky_nal(d: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut zaciatky = Vec::new();
    let mut i = 0;
    while i + 3 <= d.len() {
        if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 {
            zaciatky.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let n = zaciatky.len();
    (0..n).map(move |k| {
        let od = zaciatky[k];
        let mut do_ = if k + 1 < n { zaciatky[k + 1] - 3 } else { d.len() };
        while do_ > od && d[do_ - 1] == 0 {
            do_ -= 1; // nulové bajty pred ďalším počiatočným kódom (zero_byte, trailing_zero_8bits)
        }
        &d[od..do_]
    })
}

/// Parametre videa z prístupového celku (Annex B) podľa kodeku – `None`, ak v ňom sada parametrov nie je.
pub fn z_annex_b(kodek: &Kodek, d: &[u8]) -> Option<ParametreVidea> {
    match kodek {
        Kodek::H264 => jednotky_nal(d).find(|n| n.first().is_some_and(|b| b & 0x1F == 7)).and_then(h264),
        Kodek::Hevc => {
            jednotky_nal(d).find(|n| n.first().is_some_and(|b| (b >> 1) & 0x3F == 33)).and_then(hevc)
        }
        Kodek::Mpeg2Video => {
            let i = d.windows(4).position(|w| w == [0, 0, 1, 0xB3])?;
            mpeg2(d.get(i + 4..i + 8)?)
        }
        _ => None,
    }
}

/// **14. 12.:** rozmery, frekvencia a prekladanie zo sady parametrov v konfigurácii kodeku kontajnera – Matroska
/// `CodecPrivate`, MP4 `avcC` / `hvcC`: AVCDecoderConfigurationRecord (ISO/IEC 14496-15 §5.3.3.1.2 – po 5 bajtoch
/// počet SPS v dolných 5 bitoch, každá s dĺžkou 16 bitov) a HEVCDecoderConfigurationRecord (§8.3.3.1.2 – po 22
/// bajtoch polia jednotiek NAL podľa typu, SPS = typ 33); konfigurácia v tvare Annex B ide cez [`z_annex_b`].
/// Pre kontajner bez snímkovej frekvencie (Matroska bez `DefaultDuration` – na 02 film S3 „fps=?“ 13. 12.).
pub fn z_konfiguracie(kodek: &Kodek, k: &[u8]) -> Option<ParametreVidea> {
    if k.starts_with(&[0, 0, 1]) || k.starts_with(&[0, 0, 0, 1]) {
        return z_annex_b(kodek, k);
    }
    let nal = |d: &[u8], i: usize| -> Option<(usize, std::ops::Range<usize>)> {
        let n = u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]) as usize;
        (i + 2 + n <= d.len()).then_some((i + 2 + n, i + 2..i + 2 + n))
    };
    match kodek {
        Kodek::H264 => {
            if *k.first()? != 1 {
                return None;
            }
            let mut i = 6;
            for _ in 0..(*k.get(5)? & 0x1F) {
                let (dalsi, r) = nal(k, i)?;
                if k.get(r.start).is_some_and(|b| b & 0x1F == 7)
                    && let Some(v) = h264(&k[r])
                {
                    return Some(v);
                }
                i = dalsi;
            }
            None
        }
        Kodek::Hevc => {
            if *k.first()? != 1 {
                return None;
            }
            let mut i = 23;
            for _ in 0..*k.get(22)? {
                let typ = *k.get(i)? & 0x3F;
                let pocet = u16::from_be_bytes([*k.get(i + 1)?, *k.get(i + 2)?]);
                i += 3;
                for _ in 0..pocet {
                    let (dalsi, r) = nal(k, i)?;
                    if typ == 33
                        && let Some(v) = hevc(&k[r])
                    {
                        return Some(v);
                    }
                    i = dalsi;
                }
            }
            None
        }
        _ => None,
    }
}

fn frekvencia(cas: u32, tikov: u64) -> Option<Zlomok> {
    if cas == 0 || tikov == 0 {
        return None;
    }
    let ns = (tikov as i128 * 1_000_000_000 / cas as i128) as i64;
    crate::cas::typicka_frekvencia(ns).or_else(|| Zlomok::novy(cas as i64, tikov).ok())
}

/// Rozmery v rozumnom rozsahu (16 K × 16 K).
fn rozmery(sirka: i64, vyska: i64) -> Option<(u32, u32)> {
    ((1..=16384).contains(&sirka) && (1..=16384).contains(&vyska)).then_some((sirka as u32, vyska as u32))
}

/// Pomer strán vzorky z `aspect_ratio_idc` (H.264 tabuľka E-1, H.265 tabuľka E-1 – rovnaká).
fn pomer_vzorky(r: &mut Rbsp) -> Option<Option<(u32, u32)>> {
    if !r.bit()? {
        return Some(None);
    }
    const TAB: [(u32, u32); 17] = [
        (0, 0),
        (1, 1),
        (12, 11),
        (10, 11),
        (16, 11),
        (40, 33),
        (24, 11),
        (20, 11),
        (32, 11),
        (80, 33),
        (18, 11),
        (15, 11),
        (64, 33),
        (160, 99),
        (4, 3),
        (3, 2),
        (2, 1),
    ];
    let idc = r.u(8)?;
    Some(match idc {
        255 => Some((r.u(16)?, r.u(16)?)),
        i => TAB.get(i as usize).copied().filter(|p| p.0 > 0),
    })
}

/// Zobrazená šírka pri nečtvorcových vzorkách (výška ostáva).
fn zobrazena(v: &mut ParametreVidea, pomer: Option<(u32, u32)>) {
    if let Some((a, b)) = pomer
        && a > 0
        && b > 0
        && a != b
    {
        v.zobrazena_sirka = Some(((v.sirka as u64 * a as u64 + b as u64 / 2) / b as u64) as u32);
        v.zobrazena_vyska = Some(v.vyska);
    }
}

/// Začiatok sady parametrov H.264 po poradie obrazov.
struct ZaciatokSps {
    chroma: u32,
    bitov: u32,
    oddelene: bool,
    bitov_cisla: u32,
    bitov_poradia: Option<u32>,
}

fn zaciatok_sps(r: &mut Rbsp) -> Option<ZaciatokSps> {
    let profil = r.u(8)?;
    r.preskoc(16)?; // obmedzenia, úroveň
    r.ue()?; // seq_parameter_set_id
    let mut chroma = 1;
    let mut bitov = 8;
    let mut oddelene = false;
    if matches!(profil, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        chroma = r.ue()?;
        if chroma > 3 {
            return None;
        }
        if chroma == 3 {
            oddelene = r.bit()?; // separate_colour_plane_flag
        }
        bitov = 8 + r.ue()?.min(8);
        r.ue()?; // bit_depth_chroma_minus8
        r.bit()?; // qpprime_y_zero_transform_bypass_flag
        if r.bit()? {
            // seq_scaling_matrix_present_flag: zoznamy (7.3.2.1.1.1) – len preskočiť
            for i in 0..(if chroma == 3 { 12 } else { 8 }) {
                if r.bit()? {
                    let velkost = if i < 6 { 16 } else { 64 };
                    let (mut posledna, mut dalsia) = (8i32, 8i32);
                    for _ in 0..velkost {
                        if dalsia != 0 {
                            dalsia = (posledna + r.se()? + 256).rem_euclid(256);
                        }
                        if dalsia != 0 {
                            posledna = dalsia;
                        }
                    }
                }
            }
        }
    }
    let bitov_cisla = r.ue()?.min(12) + 4; // log2_max_frame_num_minus4
    let mut bitov_poradia = None;
    match r.ue()? {
        0 => bitov_poradia = Some(r.ue()?.min(12) + 4), // log2_max_pic_order_cnt_lsb_minus4
        1 => {
            r.bit()?;
            r.se()?;
            r.se()?;
            for _ in 0..r.ue()?.min(255) {
                r.se()?;
            }
        }
        2 => {}
        _ => return None,
    }
    Some(ZaciatokSps { chroma, bitov, oddelene, bitov_cisla, bitov_poradia })
}

/// Čo treba zo sady parametrov H.264 na prečítanie poradia zobrazenia z hlavičky rezu (7.3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PoradieH264 {
    oddelene: bool,
    bitov_cisla: u32,
    bitov_poradia: u32,
    len_snimky: bool,
}

impl PoradieH264 {
    /// `None` aj vtedy, keď poradie zobrazenia udáva tok inak než číslom v hlavičke (pic_order_cnt_type 1 a 2).
    pub fn zo_sps(nal: &[u8]) -> Option<PoradieH264> {
        let mut r = Rbsp::z_nal(nal, 1);
        let z = zaciatok_sps(&mut r)?;
        r.ue()?; // max_num_ref_frames
        r.bit()?;
        r.ue()?; // rozmery
        r.ue()?;
        let len_snimky = r.bit()?;
        let (oddelene, bitov_cisla) = (z.oddelene, z.bitov_cisla);
        Some(PoradieH264 { oddelene, bitov_cisla, bitov_poradia: z.bitov_poradia?, len_snimky })
    }

    /// Dolné bity poradia zobrazenia (pic_order_cnt_lsb) z jednotky s rezom.
    pub fn z_rezu(&self, nal: &[u8]) -> Option<i64> {
        let mut r = Rbsp::z_nal(nal, 1);
        for _ in 0..3 {
            r.ue()?; // first_mb_in_slice, slice_type, pic_parameter_set_id
        }
        r.preskoc(if self.oddelene { 2 } else { 0 })?;
        r.preskoc(self.bitov_cisla as usize)?;
        if !self.len_snimky && r.bit()? {
            r.bit()?; // bottom_field_flag
        }
        if nal.first()? & 0x1F == 5 {
            r.ue()?; // idr_pic_id
        }
        r.u(self.bitov_poradia).map(i64::from)
    }

    /// Modul dolných bitov.
    pub fn modul(&self) -> i64 {
        1 << self.bitov_poradia
    }
}

/// H.264: `seq_parameter_set_rbsp` (§7.3.2.1.1) a VUI (E.1.1) po časovanie.
pub fn h264(nal: &[u8]) -> Option<ParametreVidea> {
    let mut r = Rbsp::z_nal(nal, 1);
    let ZaciatokSps { chroma, bitov, .. } = zaciatok_sps(&mut r)?;
    r.ue()?; // max_num_ref_frames
    r.bit()?; // gaps_in_frame_num_value_allowed_flag
    let sirka_mb = r.ue()? as i64 + 1;
    let vyska_map = r.ue()? as i64 + 1;
    let len_snimky = r.bit()?;
    if !len_snimky {
        r.bit()?; // mb_adaptive_frame_field_flag
    }
    r.bit()?; // direct_8x8_inference_flag
    let (mut vl, mut vp, mut vh, mut vd) = (0i64, 0i64, 0i64, 0i64);
    if r.bit()? {
        vl = r.ue()? as i64;
        vp = r.ue()? as i64;
        vh = r.ue()? as i64;
        vd = r.ue()? as i64;
    }
    // jednotky orezania (§7.4.2.1.1, tabuľka 6-1): 4:2:0 → 2×2, 4:2:2 → 2×1, 4:4:4 a mono → 1×1
    let (sw, sh) = match chroma {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let polia = if len_snimky { 1 } else { 2 };
    let (sirka, vyska) =
        rozmery(sirka_mb * 16 - sw * (vl + vp), polia * vyska_map * 16 - sh * polia * (vh + vd))?;
    let mut v = ParametreVidea {
        sirka,
        vyska,
        bitov: Some(bitov as u8),
        prekladane: Some(!len_snimky),
        ..ParametreVidea::default()
    };
    // VUI – ak sa nedá prečítať, rozmery ostanú
    let vui = (|| -> Option<Vui> {
        if !r.bit()? {
            return Some((None, None));
        }
        let pomer = pomer_vzorky(&mut r)?;
        if r.bit()? {
            r.bit()?; // overscan_appropriate_flag
        }
        if r.bit()? {
            r.preskoc(4)?; // video_format, video_full_range_flag
            if r.bit()? {
                r.preskoc(24)?; // colour_primaries, transfer_characteristics, matrix_coefficients
            }
        }
        if r.bit()? {
            r.ue()?;
            r.ue()?;
        }
        if !r.bit()? {
            return Some((pomer, None));
        }
        let tik = r.u(32)?;
        let mierka = r.u(32)?;
        // H.264: snímka = 2 tiky (časovanie po poliach, E.2.1)
        Some((pomer, frekvencia(mierka, 2 * tik as u64)))
    })();
    if let Some((pomer, f)) = vui {
        zobrazena(&mut v, pomer);
        v.snimkova_frekvencia = f;
    }
    Some(v)
}

/// HEVC: `profile_tier_level` (§7.3.3) – preskočí sa.
fn hevc_ptl(r: &mut Rbsp, podvrstiev: u32) -> Option<()> {
    r.preskoc(96)?; // general_*: 88 bitov profilu a obmedzení + general_level_idc (8)
    let mut profil = [false; 8];
    let mut uroven = [false; 8];
    for i in 0..podvrstiev as usize {
        profil[i] = r.bit()?;
        uroven[i] = r.bit()?;
    }
    if podvrstiev > 0 {
        r.preskoc(2 * (8 - podvrstiev as usize))?;
    }
    for i in 0..podvrstiev as usize {
        if profil[i] {
            r.preskoc(88)?;
        }
        if uroven[i] {
            r.preskoc(8)?;
        }
    }
    Some(())
}

/// HEVC: `scaling_list_data` (§7.3.4) – preskočí sa.
fn hevc_zoznamy(r: &mut Rbsp) -> Option<()> {
    for velkost in 0..4 {
        let mut m = 0;
        while m < 6 {
            if !r.bit()? {
                r.ue()?; // scaling_list_pred_matrix_id_delta
            } else {
                let pocet = 64.min(1 << (4 + (velkost << 1)));
                if velkost > 1 {
                    r.se()?; // scaling_list_dc_coef_minus8
                }
                for _ in 0..pocet {
                    r.se()?;
                }
            }
            m += if velkost == 3 { 3 } else { 1 };
        }
    }
    Some(())
}

/// HEVC: `st_ref_pic_set` (§7.3.7) v SPS – vráti NumDeltaPocs tejto sady.
fn hevc_rps(r: &mut Rbsp, idx: usize, pocty: &[u32]) -> Option<u32> {
    if idx != 0 && r.bit()? {
        // inter_ref_pic_set_prediction_flag: predikcia z predošlej sady (v SPS RefRpsIdx = idx − 1)
        r.bit()?; // delta_rps_sign
        r.ue()?; // abs_delta_rps_minus1
        let mut n = 0;
        for _ in 0..=*pocty.get(idx - 1)? {
            let pouzita = r.bit()?;
            if pouzita || r.bit()? {
                n += 1;
            }
        }
        return Some(n);
    }
    let zaporne = r.ue()?;
    let kladne = r.ue()?;
    if zaporne > 16 || kladne > 16 {
        return None;
    }
    for _ in 0..zaporne + kladne {
        r.ue()?;
        r.bit()?;
    }
    Some(zaporne + kladne)
}

/// HEVC: `seq_parameter_set_rbsp` (§7.3.2.2) a VUI (E.2.1) po časovanie.
pub fn hevc(nal: &[u8]) -> Option<ParametreVidea> {
    let mut r = Rbsp::z_nal(nal, 2);
    r.u(4)?; // sps_video_parameter_set_id
    let podvrstiev = r.u(3)?;
    if podvrstiev > 6 {
        return None;
    }
    r.bit()?; // sps_temporal_id_nesting_flag
    hevc_ptl(&mut r, podvrstiev)?;
    r.ue()?; // sps_seq_parameter_set_id
    let chroma = r.ue()?;
    if chroma > 3 {
        return None;
    }
    if chroma == 3 {
        r.bit()?;
    }
    let sirka = r.ue()? as i64;
    let vyska = r.ue()? as i64;
    let (sw, sh) = match chroma {
        1 => (2, 2),
        2 => (2, 1),
        _ => (1, 1),
    };
    let (mut vl, mut vp, mut vh, mut vd) = (0i64, 0i64, 0i64, 0i64);
    if r.bit()? {
        vl = r.ue()? as i64;
        vp = r.ue()? as i64;
        vh = r.ue()? as i64;
        vd = r.ue()? as i64;
    }
    let (sirka, vyska) = rozmery(sirka - sw * (vl + vp), vyska - sh * (vh + vd))?;
    let bitov = 8 + r.ue()?.min(8);
    let mut v = ParametreVidea { sirka, vyska, bitov: Some(bitov as u8), ..ParametreVidea::default() };
    let mut farba = None;
    let vui = (|| -> Option<Vui> {
        r.ue()?; // bit_depth_chroma_minus8
        let log2_poc = r.ue()? + 4;
        let vsetky = r.bit()?;
        for _ in (if vsetky { 0 } else { podvrstiev })..=podvrstiev {
            r.ue()?;
            r.ue()?;
            r.ue()?;
        }
        for _ in 0..6 {
            r.ue()?; // veľkosti blokov a hĺbka transformácií
        }
        if r.bit()? && r.bit()? {
            hevc_zoznamy(&mut r)?;
        }
        r.preskoc(2)?; // amp_enabled_flag, sample_adaptive_offset_enabled_flag
        if r.bit()? {
            r.preskoc(8)?; // pcm_sample_bit_depth_luma/chroma
            r.ue()?;
            r.ue()?;
            r.bit()?;
        }
        let sad = r.ue()?;
        if sad > 64 {
            return None;
        }
        let mut pocty = Vec::with_capacity(sad as usize);
        for i in 0..sad as usize {
            let n = hevc_rps(&mut r, i, &pocty)?;
            pocty.push(n);
        }
        if r.bit()? {
            let dlhych = r.ue()?;
            if dlhych > 32 {
                return None;
            }
            for _ in 0..dlhych {
                r.u(log2_poc.min(16))?;
                r.bit()?;
            }
        }
        r.preskoc(2)?; // sps_temporal_mvp_enabled_flag, strong_intra_smoothing_enabled_flag
        if !r.bit()? {
            return Some((None, None));
        }
        let pomer = pomer_vzorky(&mut r)?;
        if r.bit()? {
            r.bit()?;
        }
        // **H309:** video_signal_type – rozsah a farby (E.2.1): prenos 16 = PQ (HDR10), 18 = HLG, základné farby
        // 9 = BT.2020 – prehrávač podľa nich rozhodne o HDR na výstupe
        if r.bit()? {
            r.preskoc(3)?; // video_format
            let plny = r.bit()?;
            let mut f = crate::stopa::FarbaVidea { plny_rozsah: Some(plny), ..Default::default() };
            if r.bit()? {
                f.zakladne = r.u(8)? as u8;
                f.prenos = r.u(8)? as u8;
                f.matica = r.u(8)? as u8;
            }
            farba = Some(f);
        }
        if r.bit()? {
            r.ue()?;
            r.ue()?;
        }
        r.preskoc(3)?; // neutral_chroma, field_seq, frame_field_info_present
        if r.bit()? {
            for _ in 0..4 {
                r.ue()?; // default_display_window
            }
        }
        if !r.bit()? {
            return Some((pomer, None));
        }
        let tik = r.u(32)?;
        let mierka = r.u(32)?;
        Some((pomer, frekvencia(mierka, tik as u64)))
    })();
    if let Some((pomer, f)) = vui {
        zobrazena(&mut v, pomer);
        v.snimkova_frekvencia = f;
    }
    if let Some(f) = farba {
        v.farba = f;
    }
    Some(v)
}

/// MPEG-2: 4 bajty za `sequence_header_code` – šírka 12 b, výška 12 b, pomer strán 4 b, frame_rate_code 4 b.
pub fn mpeg2(b: &[u8]) -> Option<ParametreVidea> {
    let b = b.get(..4)?;
    let sirka = ((b[0] as u32) << 4) | (b[1] as u32 >> 4);
    let vyska = (((b[1] & 0x0F) as u32) << 8) | b[2] as u32;
    let (sirka, vyska) = rozmery(sirka as i64, vyska as i64)?;
    // tabuľka 6-4 (H.262)
    let f = match b[3] & 0x0F {
        1 => Zlomok::novy(24000, 1001),
        2 => Zlomok::novy(24, 1),
        3 => Zlomok::novy(25, 1),
        4 => Zlomok::novy(30000, 1001),
        5 => Zlomok::novy(30, 1),
        6 => Zlomok::novy(50, 1),
        7 => Zlomok::novy(60000, 1001),
        8 => Zlomok::novy(60, 1),
        _ => return Some(ParametreVidea { sirka, vyska, ..ParametreVidea::default() }),
    };
    Some(ParametreVidea { sirka, vyska, snimkova_frekvencia: f.ok(), ..ParametreVidea::default() })
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zapisovač bitov s ue/se pre skúšky.
    #[derive(Default)]
    struct Zapis {
        b: Vec<bool>,
    }

    impl Zapis {
        fn u(&mut self, v: u64, n: u32) -> &mut Self {
            for i in (0..n).rev() {
                self.b.push((v >> i) & 1 == 1);
            }
            self
        }
        fn ue(&mut self, v: u32) -> &mut Self {
            let x = v as u64 + 1;
            let n = 64 - x.leading_zeros() - 1;
            self.u(0, n).u(x, n + 1)
        }
        fn bajty(&self, hlavicka: &[u8]) -> Vec<u8> {
            let mut d = hlavicka.to_vec();
            let mut b = self.b.clone();
            b.push(true); // rbsp_stop_one_bit
            while !b.len().is_multiple_of(8) {
                b.push(false);
            }
            for k in b.chunks(8) {
                d.push(k.iter().fold(0u8, |a, &x| (a << 1) | x as u8));
            }
            // bajty proti emulácii
            let mut v = Vec::new();
            let mut nul = 0;
            for (i, &x) in d.iter().enumerate() {
                if i >= hlavicka.len() && nul >= 2 && x <= 3 {
                    v.push(3);
                    nul = 0;
                }
                nul = if x == 0 { nul + 1 } else { 0 };
                v.push(x);
            }
            v
        }
    }

    #[test]
    fn h264_1080p_s_orezanim_a_vui() {
        // High (100), 4:2:0, 1920×1088 → orezanie 8 riadkov dole, VUI: SAR 1:1, 50 tikov/s pri 25 snímkach
        let mut z = Zapis::default();
        z.u(100, 8).u(0, 8).u(40, 8).ue(0).ue(1).ue(0).ue(0).u(0, 1).u(0, 1);
        z.ue(0).ue(0).ue(2).ue(4).u(0, 1).ue(119).ue(67).u(1, 1).u(1, 1);
        z.u(1, 1).ue(0).ue(0).ue(0).ue(4); // orezanie dole 4 × 2 = 8
        z.u(1, 1).u(1, 1).u(1, 8).u(0, 1).u(0, 1).u(0, 1).u(1, 1).u(1, 32).u(50, 32);
        let sps = z.bajty(&[0x67]);
        let v = h264(&sps).unwrap();
        assert_eq!((v.sirka, v.vyska, v.bitov), (1920, 1080, Some(8)));
        assert_eq!(v.snimkova_frekvencia, Zlomok::novy(25, 1).ok());
        assert_eq!(v.zobrazena_sirka, None, "SAR 1:1");
        assert_eq!(v.prekladane, Some(false), "frame_mbs_only_flag = 1");
        // 14. 12.: AVCDecoderConfigurationRecord (Matroska CodecPrivate, MP4 avcC) – 1 SPS, 1 PPS
        let mut avcc = vec![1, 100, 0, 40, 0xFF, 0xE1];
        avcc.extend((sps.len() as u16).to_be_bytes());
        avcc.extend(&sps);
        avcc.extend([1, 0, 4, 0x68, 0xEE, 0x3C, 0x80]);
        let k = z_konfiguracie(&Kodek::H264, &avcc).unwrap();
        assert_eq!((k.sirka, k.vyska, k.snimkova_frekvencia), (1920, 1080, Zlomok::novy(25, 1).ok()));
        let mut annex_b = vec![0, 0, 0, 1];
        annex_b.extend(&sps);
        assert_eq!(z_konfiguracie(&Kodek::H264, &annex_b).map(|v| v.vyska), Some(1080), "Annex B");
        for n in 0..8 + sps.len() {
            assert!(z_konfiguracie(&Kodek::H264, &avcc[..n]).is_none(), "skrátená konfigurácia {n} B");
        }
        assert!(z_konfiguracie(&Kodek::H264, &avcc[..8 + sps.len()]).is_some(), "celá SPS, PPS chýba");
        assert!(z_konfiguracie(&Kodek::H264, &[1, 100, 0, 40, 0xFF, 0xE0]).is_none(), "bez SPS");
        assert!(z_konfiguracie(&Kodek::Aac, &avcc).is_none());
        // Main (77) prekladaný 720×576 (polia), SAR 12:11 (idc 2), bez časovania
        let mut z = Zapis::default();
        z.u(77, 8)
            .u(0, 8)
            .u(30, 8)
            .ue(0)
            .ue(0)
            .ue(0)
            .ue(4)
            .ue(1)
            .u(0, 1)
            .ue(44)
            .ue(17)
            .u(0, 1)
            .u(0, 1)
            .u(1, 1);
        z.u(0, 1).u(1, 1).u(1, 1).u(2, 8).u(0, 1).u(0, 1).u(0, 1).u(0, 1);
        let v = h264(&z.bajty(&[0x67])).unwrap();
        assert_eq!((v.sirka, v.vyska), (720, 576));
        assert_eq!((v.zobrazena_sirka, v.snimkova_frekvencia), (Some(785), None));
        assert_eq!(v.prekladane, Some(true), "frame_mbs_only_flag = 0 – polia");
    }

    #[test]
    fn hevc_a_mpeg2_a_annex_b() {
        // Main, 1 vrstva, 3840×2160, 10 bitov, 1 sada RPS, VUI s časovaním 1001/60000
        let mut z = Zapis::default();
        z.u(0, 4)
            .u(0, 3)
            .u(1, 1)
            .u(0, 48)
            .u(0, 48)
            .ue(0)
            .ue(1)
            .ue(3840)
            .ue(2160)
            .u(0, 1)
            .ue(2)
            .ue(2)
            .ue(4)
            .u(1, 1);
        z.ue(4).ue(0).ue(0).ue(0).ue(3).ue(0).ue(0).ue(0).ue(0).u(0, 1).u(0, 2).u(0, 1);
        z.ue(1).ue(1).ue(0).ue(0).u(1, 1).u(0, 1).u(0, 2);
        z.u(1, 1).u(0, 1).u(0, 1).u(0, 1).u(0, 1).u(0, 3).u(0, 1).u(1, 1).u(1001, 32).u(60000, 32);
        let sps = z.bajty(&[0x42, 0x01]);
        let v = hevc(&sps).unwrap();
        assert_eq!((v.sirka, v.vyska, v.bitov), (3840, 2160, Some(10)));
        assert_eq!(v.snimkova_frekvencia, Zlomok::novy(60000, 1001).ok());
        assert_eq!(v.farba, crate::stopa::FarbaVidea::default(), "bez video_signal_type – nevedno");
        // H309: to isté s video_signal_type – BT.2020, PQ (HDR10), obmedzený rozsah
        let mut z = Zapis::default();
        z.u(0, 4)
            .u(0, 3)
            .u(1, 1)
            .u(0, 48)
            .u(0, 48)
            .ue(0)
            .ue(1)
            .ue(3840)
            .ue(2160)
            .u(0, 1)
            .ue(2)
            .ue(2)
            .ue(4)
            .u(1, 1);
        z.ue(4).ue(0).ue(0).ue(0).ue(3).ue(0).ue(0).ue(0).ue(0).u(0, 1).u(0, 2).u(0, 1);
        z.ue(1).ue(1).ue(0).ue(0).u(1, 1).u(0, 1).u(0, 2);
        z.u(1, 1).u(0, 1).u(0, 1).u(1, 1).u(5, 3).u(0, 1).u(1, 1).u(9, 8).u(16, 8).u(9, 8);
        z.u(0, 1).u(0, 3).u(0, 1).u(1, 1).u(1001, 32).u(24000, 32);
        let hdr = hevc(&z.bajty(&[0x42, 0x01])).unwrap();
        assert_eq!((hdr.farba.zakladne, hdr.farba.prenos, hdr.farba.matica), (9, 16, 9));
        assert_eq!(hdr.farba.plny_rozsah, Some(false));
        assert_eq!(hdr.snimkova_frekvencia, Zlomok::novy(24000, 1001).ok(), "časovanie za farbami ostáva");
        let mut au = vec![0, 0, 0, 1, 0x40, 0x01, 0x0C, 0, 0, 1];
        au.extend(&sps);
        au.extend([0, 0, 0, 1, 0x26, 0x01, 0xAF]);
        assert_eq!(z_annex_b(&Kodek::Hevc, &au).map(|v| v.sirka), Some(3840));
        assert!(z_annex_b(&Kodek::H264, &au).is_none());
        // 14. 12.: HEVCDecoderConfigurationRecord (hvcC) – pole VPS (typ 32) a pole SPS (typ 33)
        let mut hvcc = vec![1u8];
        hvcc.extend([0u8; 21]);
        hvcc.push(2);
        hvcc.extend([0x80 | 32, 0, 1, 0, 3, 0x40, 0x01, 0x0C]);
        hvcc.extend([0x80 | 33, 0, 1]);
        hvcc.extend((sps.len() as u16).to_be_bytes());
        hvcc.extend(&sps);
        let k = z_konfiguracie(&Kodek::Hevc, &hvcc).unwrap();
        assert_eq!((k.sirka, k.snimkova_frekvencia), (3840, Zlomok::novy(60000, 1001).ok()));
        for n in 0..hvcc.len() {
            assert!(z_konfiguracie(&Kodek::Hevc, &hvcc[..n]).is_none(), "skrátená konfigurácia {n} B");
        }
        // MPEG-2: 720 × 576, 25 snímok/s
        let v = z_annex_b(&Kodek::Mpeg2Video, &[0, 0, 1, 0xB3, 0x2D, 0x02, 0x40, 0x33, 0xFF]).unwrap();
        assert_eq!((v.sirka, v.vyska, v.snimkova_frekvencia), (720, 576, Zlomok::novy(25, 1).ok()));
        // poškodené údaje: nikdy pád
        for n in 0..sps.len() {
            let _ = hevc(&sps[..n]);
        }
        assert!(h264(&[0x67, 0xFF, 0xFF, 0xFF, 0xFF]).is_none());
        // náhodné bajty (fuzzer): nikdy pád ani nekonečná slučka
        let mut x = 0x9E37_79B9u32;
        for n in 0..3000 {
            let d: Vec<u8> = (0..(n % 90))
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x as u8
                })
                .collect();
            let _ = (h264(&d), hevc(&d), mpeg2(&d));
            for k in [Kodek::H264, Kodek::Hevc, Kodek::Mpeg2Video] {
                let _ = z_annex_b(&k, &d);
            }
        }
    }
}
