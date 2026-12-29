//! **H309b (A, 17. 12. 2026) – statické metadáta HDR zo správ SEI a HDMI InfoFrame bajt po bajte.**
//!
//! Vlastná implementácia podľa textov noriem (nič skopírované):
//! - **ITU-T H.265** D.2.28 / D.3.28 – *mastering display colour volume* (typ SEI 137): pre `c` = 0, 1, 2 dvojice
//!   `display_primaries_x/y` (u16, jednotky 0,00002; norma odporúča poradie zelená, modrá, červená),
//!   `white_point_x/y` (u16), `max_display_mastering_luminance` a `min_display_mastering_luminance` (u32, jednotky
//!   0,0001 cd/m²).
//! - **ITU-T H.265** D.2.35 / D.3.35 – *content light level information* (typ SEI 144): `max_content_light_level`
//!   a `max_pic_average_light_level` (u16, cd/m²).
//! - **ITU-T H.265** (správa typ 147) – *alternative transfer characteristics*: `preferred_transfer_characteristics`
//!   (u8). Vysielanie HLG (ETSI TS 101 154, HLG10) má vo VUI prenos 14, aby ho ukázali aj staré prijímače, a skutočný
//!   prenos 18 je až tu.
//! - **ITU-T H.265** D.2.6 + **ITU-T T.35** – *user data registered* (typ SEI 4): HDR10+ (SMPTE ST 2094-40) má
//!   kód krajiny 0xB5, kód poskytovateľa 0x003C, `provider_oriented_code` 0x0001 a `application_identifier` 4.
//! - **CTA-861-H** §6.9 – *Dynamic Range and Mastering InfoFrame* (typ 0x87, verzia 1, dĺžka 26): PB1 = EOTF
//!   (0 SDR, 1 tradičné HDR, 2 SMPTE ST 2084 = PQ, 3 HLG), PB2 = `Static_Metadata_Descriptor_ID` (0 = typ 1),
//!   PB3–PB26 = deskriptor typu 1 (CTA-861.3): 3 × (x, y) základných farieb, biely bod, max. jas mastering
//!   (1 cd/m²), min. jas mastering (0,0001 cd/m²), MaxCLL, MaxFALL – každé u16, najprv nižší bajt. Súčet všetkých
//!   bajtov paketu (hlavička aj PB0–PB26) je 0 mod 256 – PB0 je kontrolný súčet.
//!
//! Poradie základných farieb v SEI aj v InfoFrame je to isté (indexy 0, 1, 2 sa prenášajú bez premiešania), takže
//! sa nič neprehadzuje – ani vtedy, keď kódovač poradie G, B, R nedodržal.

use crate::nal::{HlavickaNal, rbsp, typ as typ_nal};
use crate::sei::spravy;

/// Typ SEI: user data registered by Rec. ITU-T T.35.
pub const SEI_T35: u32 = 4;
/// Typ SEI: mastering display colour volume.
pub const SEI_MASTERING: u32 = 137;
/// Typ SEI: content light level information.
pub const SEI_SVETLO_OBSAHU: u32 = 144;

/// Typ SEI: alternative transfer characteristics.
pub const SEI_PRENOS: u32 = 147;

/// Statické metadáta HDR v jednotkách SEI (H.265).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MetadataSei {
    /// `display_primaries` (x, y) pre c = 0, 1, 2 – jednotky 0,00002.
    pub zakladne: [(u16, u16); 3],
    /// `white_point` (x, y) – jednotky 0,00002.
    pub biely_bod: (u16, u16),
    /// `max_display_mastering_luminance` – jednotky 0,0001 cd/m².
    pub max_jas: u32,
    /// `min_display_mastering_luminance` – jednotky 0,0001 cd/m².
    pub min_jas: u32,
    /// Bola v toku správa 137.
    pub mastering: bool,
    /// `max_content_light_level` (cd/m², 0 = neznáme).
    pub max_cll: u16,
    /// `max_pic_average_light_level` (cd/m², 0 = neznáme).
    pub max_fall: u16,
    /// Bola v toku správa 144.
    pub svetlo: bool,
    /// Bola v toku správa HDR10+ (ST 2094-40).
    pub hdr10plus: bool,
    /// `preferred_transfer_characteristics` – skutočný prenos, keď je vo VUI náhradný pre staré prijímače.
    pub prenos: Option<u8>,
}

fn u16_be(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}

fn u32_be(b: &[u8], i: usize) -> u32 {
    u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

impl MetadataSei {
    /// Doplní metadáta z jednej správy SEI (`typ`, obsah). Krátka správa sa ticho preskočí – nikdy pád.
    pub fn pridaj_spravu(&mut self, typ: u32, obsah: &[u8]) {
        match typ {
            SEI_MASTERING if obsah.len() >= 24 => {
                for c in 0..3 {
                    self.zakladne[c] = (u16_be(obsah, 4 * c), u16_be(obsah, 4 * c + 2));
                }
                self.biely_bod = (u16_be(obsah, 12), u16_be(obsah, 14));
                self.max_jas = u32_be(obsah, 16);
                self.min_jas = u32_be(obsah, 20);
                self.mastering = true;
            }
            SEI_SVETLO_OBSAHU if obsah.len() >= 4 => {
                self.max_cll = u16_be(obsah, 0);
                self.max_fall = u16_be(obsah, 2);
                self.svetlo = true;
            }
            SEI_PRENOS => self.prenos = obsah.first().copied().or(self.prenos),
            SEI_T35 if je_hdr10plus(obsah) => self.hdr10plus = true,
            _ => {}
        }
    }

    /// Doplní metadáta z jednotky NAL (s 2-bajtovou hlavičkou, bez štartovacieho kódu). Spracuje len SEI
    /// predpony (typ 39) a prípony (typ 40) základnej vrstvy; ostatné jednotky a poškodené SEI ignoruje.
    /// Vráti `true`, ak jednotka bola SEI.
    pub fn pridaj_nal(&mut self, nal: &[u8]) -> bool {
        let Ok(h) = HlavickaNal::citaj(nal) else { return false };
        if h.vrstva != 0 || (h.typ != typ_nal::PREFIX_SEI && h.typ != typ_nal::SUFFIX_SEI) {
            return false;
        }
        let r = rbsp(&nal[2..]);
        if let Ok(v) = spravy(&r) {
            for (typ, obsah) in v {
                self.pridaj_spravu(typ, obsah);
            }
        }
        true
    }

    /// Metadáta z konfigurácie kodeku v kontajneri – už pri rozhodovaní o režime, pred prvým paketom:
    /// - **hvcC** (ISO/IEC 14496-15 §8.3.3.1; Matroska `CodecPrivate`, MP4): 22 B hlavičky, `numOfArrays`, potom
    ///   pre každé pole bajt s typom NAL, `numNalus` (u16) a jednotky NAL s dĺžkou u16 – programy na remux tam
    ///   bežne dávajú aj SEI predpony s 137/144;
    /// - **Annex B** (MPEG-TS, surový tok): jednotky za štartovacími kódmi.
    ///
    /// Poškodená konfigurácia = to, čo sa stihlo prečítať, nikdy pád.
    pub fn z_konfiguracie(konf: &[u8]) -> MetadataSei {
        let mut m = MetadataSei::default();
        if konf.starts_with(&[0, 0, 1]) || konf.starts_with(&[0, 0, 0, 1]) {
            for nal in crate::nal::jednotky_annex_b(konf) {
                m.pridaj_nal(nal);
            }
            return m;
        }
        if konf.first() != Some(&1) || konf.len() < 23 {
            return m;
        }
        let mut i = 23;
        for _ in 0..konf[22] {
            let Some(&[_, a, b]) = konf.get(i..i + 3).and_then(|x| <&[u8; 3]>::try_from(x).ok()) else {
                return m;
            };
            i += 3;
            for _ in 0..u16::from_be_bytes([a, b]) {
                let Some(n) = konf.get(i..i + 2).map(|x| u16::from_be_bytes([x[0], x[1]]) as usize) else {
                    return m;
                };
                let Some(nal) = konf.get(i + 2..i + 2 + n) else { return m };
                m.pridaj_nal(nal);
                i += 2 + n;
            }
        }
        m
    }

    /// Popis obrazu z VUI so skutočným prenosom.
    pub fn popis(&self, vui: Option<&crate::parametre::Vui>) -> crate::PopisObrazu {
        let mut p = crate::PopisObrazu::z_vui(vui);
        if let Some(prenos) = self.prenos {
            let (zakladne, _, matica) = p.farby.unwrap_or((2, 2, 2));
            p.farby = Some((zakladne, prenos, matica));
        }
        p
    }

    /// Má tok aspoň jednu statickú správu (137 alebo 144)?
    pub fn ma_staticke(&self) -> bool {
        self.mastering || self.svetlo
    }

    /// Deskriptor typu 1 v jednotkách CTA-861.3 (pre DRM InfoFrame a blob `hdr_output_metadata`):
    /// (základné farby, biely bod, max. jas v cd/m², min. jas v 0,0001 cd/m², MaxCLL, MaxFALL). Max. jas sa
    /// zaokrúhli na celé cd/m²; hodnoty nad rozsah u16 sa obmedzia. Bez správy 137 sú farby aj jas 0 (= neznáme,
    /// CTA-861.3 §3.2.1), bez správy 144 sú MaxCLL a MaxFALL 0.
    pub fn deskriptor(&self) -> DeskriptorTyp1 {
        let (zakladne, biely_bod, max_jas, min_jas) = if self.mastering {
            let max = (self.max_jas as u64 + 5_000) / 10_000;
            (self.zakladne, self.biely_bod, max.min(0xFFFF) as u16, self.min_jas.min(0xFFFF) as u16)
        } else {
            ([(0, 0); 3], (0, 0), 0, 0)
        };
        DeskriptorTyp1 {
            zakladne,
            biely_bod,
            max_jas,
            min_jas,
            max_cll: self.max_cll,
            max_fall: self.max_fall,
        }
    }
}

/// Je obsah správy T.35 HDR10+ (ST 2094-40)? Kód krajiny 0xB5 (USA), poskytovateľ 0x003C, kód 0x0001,
/// `application_identifier` 4.
pub fn je_hdr10plus(obsah: &[u8]) -> bool {
    obsah.len() >= 6
        && obsah[0] == 0xB5
        && obsah[1..3] == [0x00, 0x3C]
        && obsah[3..5] == [0x00, 0x01]
        && obsah[5] == 4
}

/// Static Metadata Descriptor typu 1 (CTA-861.3 §3.2.1) – jednotky InfoFrame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeskriptorTyp1 {
    pub zakladne: [(u16, u16); 3],
    pub biely_bod: (u16, u16),
    /// cd/m²
    pub max_jas: u16,
    /// 0,0001 cd/m²
    pub min_jas: u16,
    pub max_cll: u16,
    pub max_fall: u16,
}

/// EOTF v DRM InfoFrame (CTA-861-H, tab. 47).
pub const EOTF_SDR: u8 = 0;
pub const EOTF_HDR_TRADICNE: u8 = 1;
pub const EOTF_PQ: u8 = 2;
pub const EOTF_HLG: u8 = 3;

impl DeskriptorTyp1 {
    /// 12 slov u16 v poradí PB3–PB26.
    fn slova(&self) -> [u16; 12] {
        let z = &self.zakladne;
        [
            z[0].0,
            z[0].1,
            z[1].0,
            z[1].1,
            z[2].0,
            z[2].1,
            self.biely_bod.0,
            self.biely_bod.1,
            self.max_jas,
            self.min_jas,
            self.max_cll,
            self.max_fall,
        ]
    }

    /// Celý paket *Dynamic Range and Mastering InfoFrame* (CTA-861-H §6.9): HB0–HB2 a PB0–PB26 (30 B).
    pub fn infoframe(&self, eotf: u8) -> [u8; 30] {
        let mut p = [0u8; 30];
        p[0] = 0x87; // typ InfoFrame
        p[1] = 0x01; // verzia
        p[2] = 26; // dĺžka PB1–PB26
        p[4] = eotf & 0x07;
        p[5] = 0; // Static_Metadata_Descriptor_ID = typ 1
        for (i, s) in self.slova().iter().enumerate() {
            p[6 + 2 * i..8 + 2 * i].copy_from_slice(&s.to_le_bytes());
        }
        let sucet = p.iter().fold(0u8, |a, &b| a.wrapping_add(b));
        p[3] = 0u8.wrapping_sub(sucet);
        p
    }

    /// Blob `struct hdr_output_metadata` pre vlastnosť konektora `HDR_OUTPUT_METADATA` (include/uapi/drm/drm_mode.h,
    /// 32 B, malý endian ako na ARM): `metadata_type` u32 = 0, `eotf`, `metadata_type` (0), 12 × u16, 2 B zarovnania.
    /// Telo je to isté ako PB1–PB26 InfoFrame – jadro ho len zabalí.
    pub fn blob(&self, eotf: u8) -> [u8; 32] {
        let mut b = [0u8; 32];
        b[4..30].copy_from_slice(&self.infoframe(eotf)[4..30]);
        b
    }
}

/// Riadok denníka `HDR_SEI mastering=ano max_cd=1000 min_cd=0.0050 zakladne=G(8500,39850)… max_cll=… max_fall=…
/// hdr10plus=ano (H309b)`.
pub fn riadok_sei(m: &MetadataSei) -> String {
    let d = m.deskriptor();
    let ano = |b: bool| if b { "ano" } else { "nie" };
    let z = d.zakladne;
    format!(
        "HDR_SEI mastering={} max_cd={} min_cd={}.{:04} zakladne={},{};{},{};{},{} biely={},{} svetlo={} max_cll={} \
         max_fall={} hdr10plus={} (H309b)",
        ano(m.mastering),
        d.max_jas,
        d.min_jas / 10_000,
        d.min_jas % 10_000,
        z[0].0,
        z[0].1,
        z[1].0,
        z[1].1,
        z[2].0,
        z[2].1,
        d.biely_bod.0,
        d.biely_bod.1,
        ano(m.svetlo),
        d.max_cll,
        d.max_fall,
        ano(m.hdr10plus),
    )
}

#[cfg(test)]
mod testy {
    use super::*;

    /// SEI 137 + 144 typického filmu HDR10 (P3-D65 v kontajneri BT.2020, 1000 / 0,0050 cd/m², MaxCLL 1000,
    /// MaxFALL 400) – obsah správ podľa H.265 D.2.28 a D.2.35, zabalený ručne do jednotky NAL predpony SEI.
    fn nal_hdr10() -> Vec<u8> {
        let mut rbsp = vec![137u8, 24];
        for (x, y) in [(13250u16, 34500u16), (7500, 3000), (34000, 16000), (15635, 16450)] {
            rbsp.extend(x.to_be_bytes());
            rbsp.extend(y.to_be_bytes());
        }
        rbsp.extend(10_000_000u32.to_be_bytes());
        rbsp.extend(50u32.to_be_bytes());
        rbsp.extend([144u8, 4]);
        rbsp.extend(1000u16.to_be_bytes());
        rbsp.extend(400u16.to_be_bytes());
        rbsp.push(0x80);
        // hlavička NAL: typ 39 (PREFIX_SEI), vrstva 0, temporal_id_plus1 = 1; ochranné bajty 00 00 03 tam, kde
        // by inak vznikla postupnosť 00 00 0x (x ≤ 3) – tu pri 50 = 00 00 00 32
        let mut nal = vec![39 << 1, 1];
        let mut nuly = 0;
        for b in rbsp {
            if nuly >= 2 && b <= 3 {
                nal.push(3);
                nuly = 0;
            }
            nuly = if b == 0 { nuly + 1 } else { 0 };
            nal.push(b);
        }
        nal
    }

    #[test]
    fn h309b_sei_137_a_144() {
        let mut m = MetadataSei::default();
        assert!(m.pridaj_nal(&nal_hdr10()));
        assert!(m.mastering && m.svetlo && !m.hdr10plus);
        assert_eq!(m.zakladne, [(13250, 34500), (7500, 3000), (34000, 16000)]);
        assert_eq!(m.biely_bod, (15635, 16450));
        assert_eq!((m.max_jas, m.min_jas, m.max_cll, m.max_fall), (10_000_000, 50, 1000, 400));
        let d = m.deskriptor();
        assert_eq!((d.max_jas, d.min_jas), (1000, 50));
        assert_eq!(
            riadok_sei(&m),
            "HDR_SEI mastering=ano max_cd=1000 min_cd=0.0050 zakladne=13250,34500;7500,3000;34000,16000 \
             biely=15635,16450 svetlo=ano max_cll=1000 max_fall=400 hdr10plus=nie (H309b)"
        );
    }

    /// DRM InfoFrame bajt po bajte (CTA-861-H §6.9): hlavička 87 01 1A, kontrolný súčet, EOTF 2, ID 0 a 12 × u16
    /// najprv nižší bajt.
    #[test]
    fn h309b_drm_infoframe_bajt_po_bajte() {
        let mut m = MetadataSei::default();
        m.pridaj_nal(&nal_hdr10());
        let p = m.deskriptor().infoframe(EOTF_PQ);
        let ocakavane: [u8; 30] = [
            0x87, 0x01, 0x1A, 0x00, // HB0–HB2, PB0 (doplní sa nižšie)
            0x02, 0x00, // PB1 EOTF = ST 2084, PB2 typ 1
            0xC2, 0x33, 0xC4, 0x86, // G 13250 = 0x33C2, 34500 = 0x86C4
            0x4C, 0x1D, 0xB8, 0x0B, // B 7500 = 0x1D4C, 3000 = 0x0BB8
            0xD0, 0x84, 0x80, 0x3E, // R 34000 = 0x84D0, 16000 = 0x3E80
            0x13, 0x3D, 0x42, 0x40, // D65 15635 = 0x3D13, 16450 = 0x4042
            0xE8, 0x03, 0x32, 0x00, // 1000 cd/m², 50 × 0,0001 cd/m²
            0xE8, 0x03, 0x90, 0x01, // MaxCLL 1000, MaxFALL 400
        ];
        assert_eq!(p[..3], ocakavane[..3]);
        assert_eq!(p[4..], ocakavane[4..]);
        let sucet: u32 = p.iter().map(|&b| b as u32).sum();
        assert_eq!(sucet % 256, 0, "kontrolný súčet");
        assert_eq!(p[3], 0x74);
        // blob pre jadro: 4 B metadata_type = 0, potom PB1–PB26, 2 B zarovnania
        let b = m.deskriptor().blob(EOTF_PQ);
        assert_eq!(b[..4], [0, 0, 0, 0]);
        assert_eq!(b[4..30], p[4..30]);
        assert_eq!(b[30..], [0, 0]);
    }

    /// Návrat do SDR: EOTF 0 a bez metadát – paket má len hlavičku, EOTF 0 a nuly.
    #[test]
    fn h309b_infoframe_sdr_a_bez_metadat() {
        let p = MetadataSei::default().deskriptor().infoframe(EOTF_SDR);
        assert_eq!(p[..3], [0x87, 0x01, 0x1A]);
        assert!(p[4..].iter().all(|&b| b == 0));
        assert_eq!(p[3], 0u8.wrapping_sub(0x87 + 0x01 + 0x1A));
        let hlg = MetadataSei::default().deskriptor().infoframe(EOTF_HLG);
        assert_eq!(hlg[4], 3);
    }

    /// hvcC s poľami VPS (32) a SEI predpony (39) a Annex B – metadáta sa nájdu pred prvým paketom.
    #[test]
    fn h309b_sei_z_konfiguracie_kontajnera() {
        let sei = nal_hdr10();
        let vps = [0x40u8, 0x01, 0x0C, 0x01];
        let mut k = vec![1u8];
        k.extend([0u8; 21]); // zvyšok hlavičky hvcC (profil, úroveň, …) – rozbor ho nepotrebuje
        k.push(2); // numOfArrays
        k.extend([0x80 | 32, 0, 1]);
        k.extend((vps.len() as u16).to_be_bytes());
        k.extend(vps);
        k.extend([0x80 | 39, 0, 1]);
        k.extend((sei.len() as u16).to_be_bytes());
        k.extend(&sei);
        let m = MetadataSei::z_konfiguracie(&k);
        assert!(m.mastering && m.svetlo && m.max_cll == 1000);
        // useknutá konfigurácia – bez pádu, SEI chýba
        assert!(!MetadataSei::z_konfiguracie(&k[..k.len() - 5]).ma_staticke());
        assert!(!MetadataSei::z_konfiguracie(&[1, 2, 3]).ma_staticke());
        let mut ab = vec![0u8, 0, 0, 1];
        ab.extend(vps);
        ab.extend([0, 0, 1]);
        ab.extend(&sei);
        assert_eq!(MetadataSei::z_konfiguracie(&ab), m);
    }

    #[test]
    fn skutocny_prenos_hlg() {
        use crate::parametre::Vui;
        let vui = Vui { farby: Some((9, 14, 9)), ..Vui::default() };
        let mut m = MetadataSei::default();
        assert_eq!(m.popis(Some(&vui)).farby, Some((9, 14, 9)));
        assert!(m.pridaj_nal(&[39 << 1, 1, 147, 1, 18, 0x80]));
        assert_eq!(m.popis(Some(&vui)).farby, Some((9, 18, 9)));
        assert_eq!(m.popis(None).farby, Some((2, 18, 2)));
        m.pridaj_spravu(SEI_PRENOS, &[]);
        assert_eq!(m.prenos, Some(18), "prázdna správa nič nemení");
    }

    #[test]
    fn h309b_hdr10plus_a_poskodene_sei() {
        // T.35: krajina B5, poskytovateľ 003C, kód 0001, aplikácia 4, verzia 1, ďalej údaje ST 2094-40
        let obsah = [0xB5, 0x00, 0x3C, 0x00, 0x01, 0x04, 0x01, 0x40];
        assert!(je_hdr10plus(&obsah));
        assert!(!je_hdr10plus(&[0xB5, 0x00, 0x31, 0x47, 0x41, 0x39])); // ATSC A/53 (GA94) – titulky
        let mut m = MetadataSei::default();
        m.pridaj_spravu(SEI_T35, &obsah);
        assert!(m.hdr10plus && !m.ma_staticke());
        // krátke a poškodené správy – bez pádu, nič sa nezmení
        m.pridaj_spravu(SEI_MASTERING, &[1, 2, 3]);
        m.pridaj_spravu(SEI_SVETLO_OBSAHU, &[1]);
        assert!(!m.ma_staticke());
        assert!(!m.pridaj_nal(&[0x40, 0x01, 0x0C])); // VPS
        assert!(m.pridaj_nal(&[39 << 1, 1, 137, 200, 1])); // SEI dlhšia ako dáta
        assert!(!m.pridaj_nal(&[39 << 1 | 1, 0x09, 4, 1, 0])); // vrstva > 0 (Dolby Vision EL)
        // jas nad rozsah u16 sa obmedzí
        let mut v = MetadataSei { mastering: true, max_jas: u32::MAX, min_jas: 70_000, ..Default::default() };
        v.svetlo = false;
        let d = v.deskriptor();
        assert_eq!((d.max_jas, d.min_jas), (0xFFFF, 0xFFFF));
    }
}
