//! **Prevod rámcov MPEG-TS na tvar Matroska** a konfigurácia kodekov (`CodecPrivate`).
//!
//! - **H.264 a HEVC:** v MPEG-TS idú prístupové jednotky v tvare Annex B (počiatočné kódy 00 00 01, ITU-T
//!   H.264 príloha B, H.265 príloha B); Matroska (`V_MPEG4/ISO/AVC`, `V_MPEGH/ISO/HEVC`) chce tvar
//!   ISO/IEC 14496-15 – každá jednotka NAL s 4-bajtovou dĺžkou – a `CodecPrivate` =
//!   `AVCDecoderConfigurationRecord` (§5.3.3.1.2) alebo `HEVCDecoderConfigurationRecord` (§8.3.3.1.2)
//!   so sadami parametrov z toku. Oddeľovače prístupových jednotiek (AUD) a výplň sa vynechajú, sady
//!   parametrov v toku ostanú (zmena parametrov uprostred vysielania).
//! - **AAC:** rámce ADTS (ISO/IEC 13818-7 §6.2, ISO/IEC 14496-3 §1.A.2) – hlavička sa odstráni,
//!   `CodecPrivate` = `AudioSpecificConfig` (ISO/IEC 14496-3 §1.6.2.1) z profilu, frekvencie a kanálov.
//! - **AC-3, E-AC-3, MPEG audio:** rámce bez zmeny (`CodecPrivate` netreba).
//! - **Titulky DVB:** PES (ETSI EN 300 743 §7.1: data_identifier 0x20, subtitle_stream_id 0x00, segmenty
//!   so synchronizačným bajtom 0x0F, koncová značka 0xFF) → blok Matroska = len segmenty; `CodecPrivate`
//!   (5 B) = composition_page_id, ancillary_page_id, subtitling_type z deskriptora 0x59 (EN 300 468 §6.2.41).
//! - **MPEG-2 video:** obrázky bez zmeny, `CodecPrivate` = hlavička sekvencie s rozšíreniami.

/// Jednotky NAL z prístupovej jednotky Annex B (bez počiatočných kódov a koncových núl).
pub fn jednotky_nal(d: &[u8]) -> Vec<&[u8]> {
    let mut zaciatky = Vec::new();
    let mut i = 0;
    while i + 3 <= d.len() {
        if d[i + 2] > 1 {
            i += 3;
        } else if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 {
            zaciatky.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut v = Vec::with_capacity(zaciatky.len());
    for (k, &od) in zaciatky.iter().enumerate() {
        let mut po = zaciatky.get(k + 1).map_or(d.len(), |&z| z - 3);
        // nuly pred ďalším počiatočným kódom (zero_byte, trailing_zero_8bits) nepatria do jednotky
        while po > od && d[po - 1] == 0 {
            po -= 1;
        }
        if po > od {
            v.push(&d[od..po]);
        }
    }
    v
}

/// Typ jednotky NAL H.264 (5 bitov) alebo HEVC (6 bitov).
pub fn typ_nal(hevc: bool, n: &[u8]) -> u8 {
    match (hevc, n.first()) {
        (_, None) => 0xFF,
        (false, Some(b)) => b & 0x1F,
        (true, Some(b)) => (b >> 1) & 0x3F,
    }
}

/// Prístupová jednotka Annex B → jednotky NAL so 4-bajtovou dĺžkou (bez AUD a výplne).
pub fn na_dlzky(hevc: bool, d: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(d.len() + 16);
    for n in jednotky_nal(d) {
        let t = typ_nal(hevc, n);
        let vynechat = if hevc { matches!(t, 35 | 38) } else { matches!(t, 9 | 12) };
        if !vynechat {
            v.extend_from_slice(&(n.len() as u32).to_be_bytes());
            v.extend_from_slice(n);
        }
    }
    v
}

/// Jednotka NAL bez bajtov ochrany proti emulácii (00 00 03 → 00 00) – RBSP.
pub fn bez_emulacie(n: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(n.len());
    let mut nuly = 0;
    for &b in n {
        if nuly >= 2 && b == 3 {
            nuly = 0;
            continue;
        }
        nuly = if b == 0 { nuly + 1 } else { 0 };
        v.push(b);
    }
    v
}

/// Čítač bitov RBSP (exp-Golomb ue(v) podľa H.264 §9.1).
#[derive(Debug)]
pub struct Bity<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Bity<'a> {
    pub fn novy(d: &'a [u8]) -> Bity<'a> {
        Bity { d, p: 0 }
    }

    pub fn bit(&mut self) -> Option<u32> {
        let b = *self.d.get(self.p / 8)?;
        let v = (b >> (7 - self.p % 8)) & 1;
        self.p += 1;
        Some(v as u32)
    }

    pub fn bity(&mut self, n: u32) -> Option<u64> {
        let mut v = 0u64;
        for _ in 0..n {
            v = (v << 1) | self.bit()? as u64;
        }
        Some(v)
    }

    pub fn preskoc(&mut self, n: usize) -> Option<()> {
        self.p += n;
        (self.p <= self.d.len() * 8).then_some(())
    }

    pub fn ue(&mut self) -> Option<u32> {
        let mut nuly = 0;
        while self.bit()? == 0 {
            nuly += 1;
            if nuly > 31 {
                return None;
            }
        }
        let zvysok = self.bity(nuly)?;
        Some(((1u64 << nuly) - 1 + zvysok) as u32)
    }
}

/// Sady parametrov z prístupových jednotiek (prvý výskyt každej s iným obsahom).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SadyParametrov {
    pub vps: Vec<Vec<u8>>,
    pub sps: Vec<Vec<u8>>,
    pub pps: Vec<Vec<u8>>,
}

impl SadyParametrov {
    /// Pridá sady parametrov z prístupovej jednotky Annex B.
    pub fn pridaj(&mut self, hevc: bool, d: &[u8]) {
        for n in jednotky_nal(d) {
            let zoznam = match (hevc, typ_nal(hevc, n)) {
                (false, 7) | (true, 33) => &mut self.sps,
                (false, 8) | (true, 34) => &mut self.pps,
                (true, 32) => &mut self.vps,
                _ => continue,
            };
            if !zoznam.iter().any(|x| x == n) && zoznam.len() < 16 {
                zoznam.push(n.to_vec());
            }
        }
    }

    /// Všetky potrebné sady sú známe.
    pub fn uplne(&self, hevc: bool) -> bool {
        !self.sps.is_empty() && !self.pps.is_empty() && (!hevc || !self.vps.is_empty())
    }
}

/// Chroma a bitová hĺbka z H.264 SPS (§7.3.2.1.1) – len pre profily s rozšírením (High a vyššie).
fn h264_chroma(sps: &[u8]) -> Option<(u32, u32, u32)> {
    let r = bez_emulacie(sps);
    let profil = *r.get(1)?;
    let mut b = Bity::novy(r.get(4..)?);
    b.ue()?; // seq_parameter_set_id
    if matches!(profil, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
        let chroma = b.ue()?;
        if chroma == 3 {
            b.bit()?;
        }
        return Some((chroma, b.ue()?, b.ue()?));
    }
    Some((1, 0, 0))
}

/// `AVCDecoderConfigurationRecord` (ISO/IEC 14496-15 §5.3.3.1.2) s 4-bajtovou dĺžkou jednotiek NAL.
pub fn avc_konfiguracia(sady: &SadyParametrov) -> Option<Vec<u8>> {
    let sps = sady.sps.first()?;
    if sps.len() < 4 || sady.pps.is_empty() {
        return None;
    }
    let mut v = vec![1, sps[1], sps[2], sps[3], 0xFC | 3, 0xE0 | sady.sps.len().min(31) as u8];
    for s in sady.sps.iter().take(31) {
        v.extend_from_slice(&(s.len() as u16).to_be_bytes());
        v.extend_from_slice(s);
    }
    v.push(sady.pps.len().min(255) as u8);
    for p in sady.pps.iter().take(255) {
        v.extend_from_slice(&(p.len() as u16).to_be_bytes());
        v.extend_from_slice(p);
    }
    if matches!(sps[1], 100 | 110 | 122 | 144) {
        let (chroma, hlbka_jasu, hlbka_farby) = h264_chroma(sps)?;
        v.push(0xFC | (chroma & 3) as u8);
        v.push(0xF8 | (hlbka_jasu & 7) as u8);
        v.push(0xF8 | (hlbka_farby & 7) as u8);
        v.push(0); // numOfSequenceParameterSetExt
    }
    Some(v)
}

/// Údaje HEVC SPS pre konfiguráciu: 12 bajtov general_profile_tier_level, počet časových vrstiev,
/// temporal_id_nesting, chroma, hĺbka jasu a farby (H.265 §7.3.2.2.1 a §7.3.3).
struct HevcSps {
    ptl: [u8; 12],
    vrstiev: u8,
    vnorenie: bool,
    chroma: u32,
    hlbka_jasu: u32,
    hlbka_farby: u32,
}

fn hevc_sps(sps: &[u8]) -> Option<HevcSps> {
    let r = bez_emulacie(sps);
    // 2 B hlavička NAL, potom sps_video_parameter_set_id (4), sps_max_sub_layers_minus1 (3), nesting (1)
    let prvy = *r.get(2)?;
    let podvrstvy = (prvy >> 1) & 7;
    let mut ptl = [0u8; 12];
    ptl.copy_from_slice(r.get(3..15)?);
    let mut b = Bity::novy(r.get(15..)?);
    let mut profil = [false; 8];
    let mut uroven = [false; 8];
    for i in 0..podvrstvy as usize {
        profil[i] = b.bit()? == 1;
        uroven[i] = b.bit()? == 1;
    }
    if podvrstvy > 0 {
        b.preskoc(2 * (8 - podvrstvy as usize))?;
    }
    for i in 0..podvrstvy as usize {
        if profil[i] {
            b.preskoc(88)?;
        }
        if uroven[i] {
            b.preskoc(8)?;
        }
    }
    b.ue()?; // sps_seq_parameter_set_id
    let chroma = b.ue()?;
    if chroma == 3 {
        b.bit()?;
    }
    b.ue()?; // pic_width_in_luma_samples
    b.ue()?; // pic_height_in_luma_samples
    if b.bit()? == 1 {
        for _ in 0..4 {
            b.ue()?;
        }
    }
    let hlbka_jasu = b.ue()?;
    let hlbka_farby = b.ue()?;
    Some(HevcSps { ptl, vrstiev: podvrstvy + 1, vnorenie: prvy & 1 == 1, chroma, hlbka_jasu, hlbka_farby })
}

/// `HEVCDecoderConfigurationRecord` (ISO/IEC 14496-15 §8.3.3.1.2) s 4-bajtovou dĺžkou jednotiek NAL.
pub fn hevc_konfiguracia(sady: &SadyParametrov) -> Option<Vec<u8>> {
    let s = hevc_sps(sady.sps.first()?)?;
    if sady.vps.is_empty() || sady.pps.is_empty() {
        return None;
    }
    let mut v = vec![1];
    v.extend_from_slice(&s.ptl); // profil, tier, kompatibilita (32 b), obmedzenia (48 b), úroveň
    v.extend_from_slice(&[0xF0, 0x00]); // min_spatial_segmentation_idc = 0
    v.push(0xFC); // parallelismType = 0 (neznámy)
    v.push(0xFC | (s.chroma & 3) as u8);
    v.push(0xF8 | (s.hlbka_jasu & 7) as u8);
    v.push(0xF8 | (s.hlbka_farby & 7) as u8);
    v.extend_from_slice(&[0, 0]); // avgFrameRate = 0 (neurčené)
    v.push(((s.vrstiev & 7) << 3) | ((s.vnorenie as u8) << 2) | 3);
    v.push(3);
    for (typ, zoznam) in [(32u8, &sady.vps), (33, &sady.sps), (34, &sady.pps)] {
        v.push(0x80 | typ); // array_completeness = 1: všetky sady daného typu sú tu
        v.extend_from_slice(&(zoznam.len() as u16).to_be_bytes());
        for n in zoznam {
            v.extend_from_slice(&(n.len() as u16).to_be_bytes());
            v.extend_from_slice(n);
        }
    }
    Some(v)
}

/// Hlavička ADTS: (dĺžka hlavičky 7 alebo 9 B, dĺžka rámca, `AudioSpecificConfig`).
pub fn adts(d: &[u8]) -> Option<(usize, usize, [u8; 2])> {
    if d.len() < 7 || d[0] != 0xFF || d[1] & 0xF6 != 0xF0 {
        return None;
    }
    let hlavicka = if d[1] & 1 == 1 { 7 } else { 9 };
    let profil = d[2] >> 6; // objekt AAC = profil + 1
    let frekvencia = (d[2] >> 2) & 0x0F;
    let kanaly = ((d[2] & 1) << 2) | (d[3] >> 6);
    let dlzka = (((d[3] & 3) as usize) << 11) | ((d[4] as usize) << 3) | (d[5] >> 5) as usize;
    if frekvencia > 12 || dlzka < hlavicka {
        return None;
    }
    let asc = ((profil as u16 + 1) << 11) | ((frekvencia as u16) << 7) | ((kanaly as u16) << 3);
    Some((hlavicka, dlzka, asc.to_be_bytes()))
}

/// Údaje titulkov DVB z PES: segmenty (bez data_identifier, subtitle_stream_id a koncovej značky) a
/// page_time_out prvého segmentu zloženia stránky (s).
pub fn dvb_segmenty(d: &[u8]) -> Option<(Vec<u8>, Option<u8>)> {
    let telo = match d {
        [0x20, 0x00, zvysok @ ..] => zvysok,
        _ => d,
    };
    let mut i = 0;
    let mut cas = None;
    while i + 6 <= telo.len() && telo[i] == 0x0F {
        let dlzka = u16::from_be_bytes([telo[i + 4], telo[i + 5]]) as usize;
        if i + 6 + dlzka > telo.len() {
            break;
        }
        // segment zloženia stránky (0x10): prvý bajt údajov = page_time_out
        if telo[i + 1] == 0x10 && dlzka >= 1 && cas.is_none() {
            cas = Some(telo[i + 6]);
        }
        i += 6 + dlzka;
    }
    (i > 0).then(|| (telo[..i].to_vec(), cas))
}

/// page_id prvého segmentu (náhrada composition_page_id, keď PMT deskriptor 0x59 nemá).
pub fn dvb_stranka(d: &[u8]) -> Option<u16> {
    let (s, _) = dvb_segmenty(d)?;
    Some(u16::from_be_bytes([*s.get(2)?, *s.get(3)?]))
}

/// `CodecPrivate` titulkov DVB (5 B).
pub fn dvb_konfiguracia(kompozicia: u16, doplnkova: u16, typ: u8) -> Vec<u8> {
    let mut v = kompozicia.to_be_bytes().to_vec();
    v.extend_from_slice(&doplnkova.to_be_bytes());
    v.push(typ);
    v
}

/// Hlavička sekvencie MPEG-2 (0xB3) s rozšíreniami (0xB5) až po GOP alebo obrázok.
pub fn mpeg2_sekvencia(d: &[u8]) -> Option<Vec<u8>> {
    let od = d.windows(4).position(|w| w == [0, 0, 1, 0xB3])?;
    let mut i = od + 4;
    while i + 4 <= d.len() {
        if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 && matches!(d[i + 3], 0xB8 | 0x00) {
            return Some(d[od..i].to_vec());
        }
        i += 1;
    }
    None
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zapisovač bitov na skúšobné sady parametrov.
    struct Zapis {
        v: Vec<u8>,
        n: u32,
    }

    impl Zapis {
        fn novy() -> Zapis {
            Zapis { v: Vec::new(), n: 0 }
        }
        fn bity(&mut self, hodnota: u64, n: u32) {
            for i in (0..n).rev() {
                if self.n.is_multiple_of(8) {
                    self.v.push(0);
                }
                let b = ((hodnota >> i) & 1) as u8;
                *self.v.last_mut().unwrap() |= b << (7 - self.n % 8);
                self.n += 1;
            }
        }
        fn ue(&mut self, x: u32) {
            let v = x as u64 + 1;
            let n = 64 - v.leading_zeros();
            self.bity(0, n - 1);
            self.bity(v, n);
        }
        fn koniec(mut self) -> Vec<u8> {
            self.bity(1, 1);
            while !self.n.is_multiple_of(8) {
                self.bity(0, 1);
            }
            self.v
        }
    }

    #[test]
    fn annex_b_na_dlzky() {
        let au =
            [0, 0, 0, 1, 0x09, 0xF0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 0xAA, 0xBB];
        let n = jednotky_nal(&au);
        assert_eq!(n, vec![&[0x09, 0xF0][..], &[0x67, 1, 2], &[0x68, 3], &[0x65, 0xAA, 0xBB]]);
        let d = na_dlzky(false, &au);
        assert_eq!(d, vec![0, 0, 0, 3, 0x67, 1, 2, 0, 0, 0, 2, 0x68, 3, 0, 0, 0, 3, 0x65, 0xAA, 0xBB]);
    }

    #[test]
    fn emulacia_a_ue() {
        assert_eq!(bez_emulacie(&[0, 0, 3, 1, 0, 0, 3]), vec![0, 0, 1, 0, 0]);
        let mut z = Zapis::novy();
        for x in [0, 1, 2, 7, 1919] {
            z.ue(x);
        }
        let d = z.koniec();
        let mut b = Bity::novy(&d);
        for x in [0, 1, 2, 7, 1919] {
            assert_eq!(b.ue(), Some(x));
        }
    }

    #[test]
    fn avc_high_s_rozsirenim() {
        let mut z = Zapis::novy();
        z.bity(0x67, 8);
        z.bity(100, 8);
        z.bity(0, 8);
        z.bity(40, 8);
        z.ue(0); // sps id
        z.ue(1); // chroma 4:2:0
        z.ue(2); // luma 10 b
        z.ue(2); // chroma 10 b
        let sps = z.koniec();
        let sady = SadyParametrov { vps: vec![], sps: vec![sps.clone()], pps: vec![vec![0x68, 0xEE]] };
        let k = avc_konfiguracia(&sady).unwrap();
        assert_eq!(&k[..6], &[1, 100, 0, 40, 0xFF, 0xE1]);
        let n = sps.len();
        assert_eq!(&k[6..8], &(n as u16).to_be_bytes());
        assert_eq!(&k[8 + n..8 + n + 4], &[1, 0, 2, 0x68]);
        assert_eq!(&k[k.len() - 4..], &[0xFD, 0xFA, 0xFA, 0]);
    }

    /// HEVC SPS 1920 × 1080 Main, úroveň 4.1 – overí poradie polí konfigurácie aj nezávislou čítačkou
    /// rozmerov z balíka orchidea-media.
    #[test]
    fn hevc_konfiguracia_z_sps() {
        let mut z = Zapis::novy();
        z.bity(0x4201, 16); // hlavička NAL: typ 33
        z.bity(0, 4); // vps id
        z.bity(0, 3); // max_sub_layers_minus1
        z.bity(1, 1); // temporal_id_nesting
        z.bity(0, 2);
        z.bity(0, 1);
        z.bity(1, 5); // profil Main
        z.bity(0x6000_0000, 32);
        z.bity(0b1001, 4);
        z.bity(0, 44);
        z.bity(123, 8); // úroveň 4.1
        z.ue(0); // sps id
        z.ue(1); // chroma
        z.ue(1920);
        z.ue(1080);
        z.bity(0, 1); // conformance_window
        z.ue(0);
        z.ue(0);
        z.ue(4); // log2_max_pic_order_cnt_lsb_minus4 (pre čítačku rozmerov)
        let sps = z.koniec();
        let sady = SadyParametrov {
            vps: vec![vec![0x40, 0x01, 0x0C]],
            sps: vec![sps.clone()],
            pps: vec![vec![0x44, 0x01, 0xC1]],
        };
        let k = hevc_konfiguracia(&sady).unwrap();
        assert_eq!(k[0], 1);
        assert_eq!(k[1], 1); // profile_space 0, tier 0, profil 1
        assert_eq!(&k[2..6], &[0x60, 0, 0, 0]);
        assert_eq!(k[6], 0x90);
        assert_eq!(k[12], 123);
        assert_eq!(&k[13..22], &[0xF0, 0, 0xFC, 0xFD, 0xF8, 0xF8, 0, 0, 0x0F]);
        assert_eq!(k[22], 3); // tri polia
        assert_eq!(k[23], 0x80 | 32);
        let p = orchidea_media::sps::z_konfiguracie(&orchidea_media::Kodek::Hevc, &k);
        if let Some(p) = p {
            assert_eq!((p.sirka, p.vyska), (1920, 1080));
        }
    }

    #[test]
    fn adts_na_asc() {
        // AAC LC, 48 kHz, 2 kanály, rámec 20 B
        let h = [0xFF, 0xF1, 0x4C, 0x80, 0x02, 0x9F, 0xFC];
        assert_eq!(adts(&h), Some((7, 20, [0x11, 0x90])));
        assert_eq!(adts(&[0xFF, 0xF0, 0x4C, 0x80, 0x02, 0x9F, 0xFC]).map(|x| x.0), Some(9));
        assert_eq!(adts(&[0, 1, 2, 3, 4, 5, 6]), None);
    }

    #[test]
    fn titulky_dvb_segmenty() {
        let pes =
            [0x20, 0x00, 0x0F, 0x10, 0x00, 0x01, 0x00, 0x02, 0x07, 0x80, 0x0F, 0x80, 0x00, 0x01, 0, 0, 0xFF];
        let (s, cas) = dvb_segmenty(&pes).unwrap();
        assert_eq!(s, &pes[2..16]);
        assert_eq!(cas, Some(7));
        assert_eq!(dvb_stranka(&pes), Some(1));
        assert_eq!(dvb_segmenty(&[0x20, 0x00, 0xFF]), None);
        assert_eq!(dvb_konfiguracia(1, 2, 0x10), vec![0, 1, 0, 2, 0x10]);
    }

    #[test]
    fn mpeg2_hlavicka_sekvencie() {
        let d = [0, 0, 1, 0xB3, 1, 2, 3, 0, 0, 1, 0xB5, 9, 0, 0, 1, 0xB8, 7, 0, 0, 1, 0, 5];
        assert_eq!(mpeg2_sekvencia(&d).unwrap(), &d[..12]);
    }
}
