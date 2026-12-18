//! **H309 (A, 17. 12. 2026) – HDR10 do televízora podľa EDID, inak bezpečne ako SDR.**
//!
//! Vlastník 17. 12. 20:15–20:21: knižnica 4K je takmer celá HDR10 (často HDR10+, veľmi často Dolby Vision); jeho TV
//! hlási podľa obchodu HDR10 aj Dolby Vision, ale robíme pre **všetky** televízory – rozhoduje len EDID, nič podľa
//! modelu.
//!
//! - **EDID** (CTA-861-H): blok *HDR Static Metadata* (rozšírená značka 6 – EOTF: SDR, tradičné HDR, SMPTE ST 2084
//!   = PQ, HLG; typ statických metadát 1; jas), *Vendor-Specific Video Data Block* (rozšírená značka 1) s OUI Dolby
//!   (00-D0-46 – len do denníka, DV na výstup nerobíme: licencované) a HDR10+ (90-84-8B – len do denníka; dynamické
//!   metadáta ST 2094-40 sú ďalší krok) a režimy 2160p (z KMS). Riadok `EDID_HDR …`.
//! - **Rozhodnutie:** video PQ (prenos 16 – HDR10, HDR10+, DV 7/8.1 ako HDR10) a TV s PQ → HDR10; video HLG
//!   (prenos 18) a TV s HLG → HLG; inak obraz ako SDR (`hdr=ako_sdr`). Riadok `FILM_HDR …`.
//! - **Výstup:** vlastnosť konektora `HDR_OUTPUT_METADATA` (meson-drm ju v jadre 6.18 pripája pre G12A/SM1 –
//!   `meson_encoder_hdmi.c`; dw-hdmi potom pošle HDMI Dynamic Range and Mastering InfoFrame – CTA-861-H §6.9).
//!   Blob = `struct hdr_output_metadata` (include/uapi/drm/drm_mode.h) – 32 B.
//!
//! **[H]** nezmerané na 02: farebná matica AVI InfoFrame ostáva BT.709 (meson nemá vlastnosť `Colorspace`), výstup
//! HDMI je 8-bitový (`max_bpc` 8) – TV v režime HDR10 berie PQ z DRM InfoFrame; farby BT.2020 väčšina TV v režime HDR
//! predpokladá. Prevod PQ → SDR (tónová mapa) a BT.2020 → BT.709 by potreboval modul HDR VPU v jadre (ďalší krok).

/// Čo hlási televízor v EDID o HDR.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdidHdr {
    /// blok HDR Static Metadata je v EDID
    pub blok: bool,
    pub sdr: bool,
    /// tradičná gama v HDR rozsahu
    pub hdr_tradicne: bool,
    /// SMPTE ST 2084 (PQ) – HDR10
    pub pq: bool,
    pub hlg: bool,
    /// statické metadáta typu 1 (ST 2086, MaxCLL, MaxFALL)
    pub metadata_typ1: bool,
    /// najvyšší jas televízora (cd/m², CTA-861-H: 50 · 2^(kód/32)); `None` = nehlási
    pub max_cd: Option<u32>,
    /// Vendor-Specific Video Data Block Dolby Vision
    pub dv_vsvdb: bool,
    /// Vendor-Specific Video Data Block HDR10+
    pub hdr10plus_vsvdb: bool,
}

/// OUI Dolby Laboratories (IEEE, v EDID od najnižšieho bajtu).
const OUI_DOLBY: [u8; 3] = [0x46, 0xD0, 0x00];
/// OUI HDR10+ Technologies (IEEE 90-84-8B, v EDID od najnižšieho bajtu).
const OUI_HDR10PLUS: [u8; 3] = [0x8B, 0x84, 0x90];

/// Rozbor EDID (základný blok + rozšírenia CTA-861). Neplatné či krátke EDID = prázdny výsledok, nikdy pád.
pub fn edid_hdr(edid: &[u8]) -> EdidHdr {
    let mut v = EdidHdr::default();
    let pocet = edid.get(126).copied().unwrap_or(0) as usize;
    for r in 1..=pocet {
        let Some(b) = edid.get(r * 128..(r + 1) * 128) else { break };
        if b[0] != 0x02 {
            continue;
        }
        let koniec = (b[2] as usize).clamp(4, 127);
        let mut i = 4;
        while i < koniec {
            let (znacka, dlzka) = (b[i] >> 5, (b[i] & 0x1F) as usize);
            let Some(d) = b.get(i + 1..(i + 1 + dlzka).min(koniec)) else { break };
            if znacka == 7 && !d.is_empty() {
                match (d[0], &d[1..]) {
                    (6, p) if !p.is_empty() => {
                        v.blok = true;
                        v.sdr = p[0] & 1 != 0;
                        v.hdr_tradicne = p[0] & 2 != 0;
                        v.pq = p[0] & 4 != 0;
                        v.hlg = p[0] & 8 != 0;
                        v.metadata_typ1 = p.get(1).is_some_and(|m| m & 1 != 0);
                        v.max_cd = p
                            .get(2)
                            .filter(|&&k| k != 0)
                            .map(|&k| (50.0 * 2f64.powf(k as f64 / 32.0)).round() as u32);
                    }
                    (1, p) if p.len() >= 3 => {
                        v.dv_vsvdb |= p[..3] == OUI_DOLBY;
                        v.hdr10plus_vsvdb |= p[..3] == OUI_HDR10PLUS;
                    }
                    _ => {}
                }
            }
            i += 1 + dlzka;
        }
    }
    v
}

/// Riadok `EDID_HDR blok_hdr=ano eotf=sdr,pq,hlg metadata_typ1=ano max_cd=… dv_vsvdb=nie hdr10plus_vsvdb=nie
/// rezimy_2160p=23.976,24,25,30 (H309)`; `rezimy_2160p` = obnovy režimov 3840 × 2160 z KMS.
pub fn riadok_edid(e: &EdidHdr, rezimy_2160p: &[f64]) -> String {
    let ano = |b: bool| if b { "ano" } else { "nie" };
    let eotf: Vec<&str> = [(e.sdr, "sdr"), (e.hdr_tradicne, "hdr"), (e.pq, "pq"), (e.hlg, "hlg")]
        .into_iter()
        .filter_map(|(b, t)| b.then_some(t))
        .collect();
    let mut obnovy: Vec<String> = rezimy_2160p
        .iter()
        .map(|f| {
            let t = format!("{f:.3}");
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        })
        .collect();
    obnovy.dedup();
    format!(
        "EDID_HDR blok_hdr={} eotf={} metadata_typ1={} max_cd={} dv_vsvdb={} hdr10plus_vsvdb={} rezimy_2160p={} (H309)",
        ano(e.blok),
        if eotf.is_empty() { "-".into() } else { eotf.join(",") },
        ano(e.metadata_typ1),
        e.max_cd.map_or("-".into(), |c| c.to_string()),
        ano(e.dv_vsvdb),
        ano(e.hdr10plus_vsvdb),
        if obnovy.is_empty() { "-".into() } else { obnovy.join(",") }
    )
}

/// Čo ide do televízora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VystupHdr {
    /// video SDR – bez metadát
    Sdr,
    /// HDR10 (PQ, statické metadáta)
    Hdr10,
    /// HLG
    Hlg,
    /// video HDR, ale TV (alebo jadro) HDR nevie – obraz ako SDR
    AkoSdr,
}

impl VystupHdr {
    pub fn text(self) -> &'static str {
        match self {
            VystupHdr::Sdr => "sdr",
            VystupHdr::Hdr10 => "hdr10",
            VystupHdr::Hlg => "hlg",
            VystupHdr::AkoSdr => "sdr",
        }
    }

    /// EOTF pre DRM InfoFrame (CTA-861-H tab. 49: 2 = SMPTE ST 2084, 3 = HLG); `None` = bez metadát.
    pub fn eotf(self) -> Option<u8> {
        match self {
            VystupHdr::Hdr10 => Some(2),
            VystupHdr::Hlg => Some(3),
            _ => None,
        }
    }
}

/// Prenosová funkcia videa (ITU-T H.273 `TransferCharacteristics`): 16 = PQ, 18 = HLG.
pub const PRENOS_PQ: u8 = 16;
pub const PRENOS_HLG: u8 = 18;

/// Rozhodnutie: `prenos` videa (VUI/kontajner), EDID televízora, či jadro má vlastnosť `HDR_OUTPUT_METADATA`
/// a prepínač `hdr`. Vráti výstup a dôvod do denníka.
pub fn rozhodni(
    prenos: u8,
    edid: Option<&EdidHdr>,
    jadro_vie: bool,
    zapnute: bool,
) -> (VystupHdr, &'static str) {
    let (pq, hlg) = (prenos == PRENOS_PQ, prenos == PRENOS_HLG);
    if !pq && !hlg {
        return (VystupHdr::Sdr, "video_sdr");
    }
    let Some(e) = edid else { return (VystupHdr::AkoSdr, "bez_edid") };
    let tv = if pq { e.pq } else { e.hlg };
    if !tv {
        return (VystupHdr::AkoSdr, if pq { "tv_bez_pq" } else { "tv_bez_hlg" });
    }
    if !zapnute {
        return (VystupHdr::AkoSdr, "hdr_vypnute");
    }
    if !jadro_vie {
        return (VystupHdr::AkoSdr, "jadro_bez_hdr_metadata");
    }
    (if pq { VystupHdr::Hdr10 } else { VystupHdr::Hlg }, "edid")
}

/// Statické metadáta pre DRM InfoFrame (CTA-861.3 / SMPTE ST 2086). Chromatickosti v jednotkách 0,00002,
/// jas mastering v cd/m² (max) a 0,0001 cd/m² (min), MaxCLL a MaxFALL v cd/m² (0 = neznáme).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatickeMetadata {
    /// poradie ako v SEI mastering display (ITU-T H.265 D.3.28): zelená, modrá, červená
    pub zakladne: [(u16, u16); 3],
    pub biely_bod: (u16, u16),
    pub max_jas: u16,
    pub min_jas: u16,
    pub max_cll: u16,
    pub max_fall: u16,
}

impl StatickeMetadata {
    /// **[H]** Bez SEI zo súboru: základné farby BT.2020, biely bod D65, mastering 1000 cd/m² a 0,005 cd/m² (bežné
    /// pri filmoch HDR10), MaxCLL a MaxFALL neznáme (0 – TV použije vlastné nastavenie). Čítanie SEI 137/144 zo
    /// súboru je ďalší krok.
    pub const BT2020: StatickeMetadata = StatickeMetadata {
        zakladne: [(8500, 39850), (6550, 2300), (35400, 14600)],
        biely_bod: (15635, 16450),
        max_jas: 1000,
        min_jas: 50,
        max_cll: 0,
        max_fall: 0,
    };
}

/// Blob `struct hdr_output_metadata` (32 B, poradie bajtov hostiteľa – na ARM malý endian): `metadata_type` (u32,
/// 0 = HDMI_STATIC_METADATA_TYPE1), potom `hdr_metadata_infoframe`: `eotf`, `metadata_type` (0), 3 × (x, y)
/// základných farieb, biely bod, max a min jas mastering, MaxCLL, MaxFALL (u16), na konci 2 B zarovnania.
pub fn blob_metadat(eotf: u8, m: &StatickeMetadata) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[4] = eotf;
    let mut slova: Vec<u16> = Vec::with_capacity(12);
    for (x, y) in m.zakladne.iter().chain(std::iter::once(&m.biely_bod)) {
        slova.extend([*x, *y]);
    }
    slova.extend([m.max_jas, m.min_jas, m.max_cll, m.max_fall]);
    for (i, s) in slova.iter().enumerate() {
        b[6 + 2 * i..8 + 2 * i].copy_from_slice(&s.to_ne_bytes());
    }
    b
}

/// Riadok `FILM_HDR video=pq zakladne=9 edid_eotf=sdr,pq vystup=hdr10 dovod=edid (H309)`; pri obraze HDR ako SDR
/// navyše `hdr=ako_sdr`.
pub fn riadok_filmu(prenos: u8, zakladne: u8, edid: Option<&EdidHdr>, v: VystupHdr, dovod: &str) -> String {
    let video = match prenos {
        PRENOS_PQ => "pq",
        PRENOS_HLG => "hlg",
        _ => "sdr",
    };
    let eotf = edid.map_or("-".to_string(), |e| {
        let t: Vec<&str> = [(e.sdr, "sdr"), (e.pq, "pq"), (e.hlg, "hlg")]
            .into_iter()
            .filter_map(|(b, t)| b.then_some(t))
            .collect();
        if t.is_empty() { "-".into() } else { t.join(",") }
    });
    format!(
        "FILM_HDR video={video} prenos={prenos} zakladne={zakladne} edid_eotf={eotf} vystup={}{} dovod={dovod} (H309)",
        v.text(),
        if v == VystupHdr::AkoSdr { " hdr=ako_sdr" } else { "" }
    )
}

/// **H309 (rozhodnutie vlákna A 18. 12. 3:20, vlastník súhlasí):** zobrazí TV verziu s formátmi HDR `formaty`
/// (`hdr_formats` servera, malé písmená; `dv` = Dolby Vision so základnou vrstvou HDR10) ako HDR? `None` = EDID
/// nevedno (nerozhoduje sa nič); `Some(false)` = TV HDR tejto verzie nevie – ponúknuť FHD, inak upozorniť.
///
/// **H325:** Dolby Vision 8.4 hlási server ako `dv` + `hlg` – základná vrstva je HLG, nie PQ. Predtým sa `dv`
/// rátalo vždy ako PQ: TV s PQ bez HLG by verziu dostala a obraz HLG by išiel ako SDR (bledé farby) bez hlásenia.
pub fn tv_zobrazi_hdr(formaty: &[String], edid: Option<&EdidHdr>) -> Option<bool> {
    let e = edid?;
    let f = |x: &str| formaty.iter().any(|h| h.eq_ignore_ascii_case(x));
    let hlg = f("hlg");
    let pq = f("hdr10") || f("hdr10plus") || ((f("dv") || f("dovi")) && !hlg);
    if !pq && !hlg {
        return Some(true);
    }
    Some((pq && e.pq) || (!pq && hlg && e.hlg))
}

/// **H325 – jas rozhrania (OSD, titulky) pri výstupe HDR.** Rovina OSD je kreslená pre SDR (0–255, krivka
/// ITU-R BT.1886, gama 2,4). V režime HDR televízor číta ten istý signál krivkou PQ: biela 255 = 10 000 cd/m², teda
/// najvyšší jas televízora – titulky a panel svietia viac než čokoľvek vo filme. ITU-R BT.2408 (§2.2 a tab. 1:
/// referenčná biela HDR pre grafiku) určuje bielu SDR grafiky na **203 cd/m²** = 58 % signálu PQ a 75 % signálu
/// HLG. Tabuľka prevedie hodnotu kanála SDR na signál výstupu (plný rozsah 0–255, na rozsah videa ho prevedie
/// obvod obrazu ako doteraz):
/// - **PQ** (EOTF 2, SMPTE ST 2084 / BT.2100 tab. 4): L = 203 · (v/255)^2,4; N = ((c1 + c2·Y^m1)/(1 + c3·Y^m1))^m2,
///   Y = L/10 000;
/// - **HLG** (EOTF 3, BT.2100 tab. 5, menovitý jas 1000 cd/m², gama sústavy 1,2 – pre sivú je OOTF skalár):
///   E = (L/1000)^(1/1,2); signál = √(3E) pre E ≤ 1/12, inak a·ln(12E − b) + c.
///
/// Iný EOTF = `None` (rozhranie bez zmeny). Základné farby sa neprevádzajú (BT.709 čítané ako BT.2020 – farby
/// rozhrania sú o niečo sýtejšie, biela a sivá ostávajú neutrálne).
pub fn tabulka_osd(eotf: u8) -> Option<[u8; 256]> {
    const BIELA_CD: f64 = 203.0;
    let signal: fn(f64) -> f64 = match eotf {
        2 => |l| {
            let (m1, m2) = (2610.0 / 16384.0, 2523.0 / 4096.0 * 128.0);
            let (c1, c2, c3) = (3424.0 / 4096.0, 2413.0 / 4096.0 * 32.0, 2392.0 / 4096.0 * 32.0);
            let y = (l / 10_000.0).powf(m1);
            ((c1 + c2 * y) / (1.0 + c3 * y)).powf(m2)
        },
        3 => |l| {
            let (a, b, c) = (0.178_832_77, 0.284_668_92, 0.559_910_73);
            let e = (l / 1000.0).powf(1.0 / 1.2);
            if e <= 1.0 / 12.0 { (3.0 * e).sqrt() } else { a * (12.0 * e - b).ln() + c }
        },
        _ => return None,
    };
    let mut t = [0u8; 256];
    for (v, x) in t.iter_mut().enumerate().skip(1) {
        let l = BIELA_CD * (v as f64 / 255.0).powf(2.4);
        *x = (signal(l) * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    Some(t)
}

/// **H325:** bod ARGB8888 s predvynásobenou priehľadnosťou (bajty B, G, R, A) cez tabuľku [`tabulka_osd`]:
/// kanál sa najprv vydelí priehľadnosťou (tabuľka platí pre farbu, nie pre farbu × priehľadnosť), prevedie
/// a znova vynásobí. Úplne priehľadný bod a priehľadnosť ostávajú bez zmeny.
pub fn bod_osd(bod: [u8; 4], t: &[u8; 256]) -> [u8; 4] {
    let a = bod[3] as u32;
    if a == 0 {
        return bod;
    }
    let kanal = |c: u8| -> u8 {
        if a == 255 {
            return t[c as usize];
        }
        let farba = ((c as u32 * 255 + a / 2) / a).min(255);
        ((t[farba as usize] as u32 * a + 127) / 255) as u8
    };
    [kanal(bod[0]), kanal(bod[1]), kanal(bod[2]), bod[3]]
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// EDID s rozšírením CTA-861: blok HDR (EOTF SDR + PQ + HLG, typ 1, max 96 → 400 cd/m²), VSVDB Dolby a HDR10+.
    fn edid(bloky: &[&[u8]]) -> Vec<u8> {
        let mut e = vec![0u8; 256];
        e[..8].copy_from_slice(&[0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0]);
        e[126] = 1;
        let c = &mut e[128..];
        c[0] = 0x02;
        c[1] = 0x03;
        let mut i = 4;
        for b in bloky {
            c[i..i + b.len()].copy_from_slice(b);
            i += b.len();
        }
        c[2] = i as u8;
        e
    }

    #[test]
    fn h309_edid_hdr() {
        let audio: &[u8] = &[0x23, 0x09, 0x07, 0x07];
        let hdr: &[u8] = &[0xE6, 0x06, 0x0D, 0x01, 96, 64, 0];
        let dv: &[u8] = &[0xE7, 0x01, 0x46, 0xD0, 0x00, 0x44, 0x4B, 0x80];
        let plus: &[u8] = &[0xE5, 0x01, 0x8B, 0x84, 0x90, 0x01];
        let e = edid_hdr(&edid(&[audio, hdr, dv, plus]));
        assert!(e.blok && e.sdr && e.pq && e.hlg && !e.hdr_tradicne && e.metadata_typ1);
        assert_eq!(e.max_cd, Some(400));
        assert!(e.dv_vsvdb && e.hdr10plus_vsvdb);
        assert_eq!(
            riadok_edid(&e, &[23.976, 24.0, 25.0, 30.0, 30.0]),
            "EDID_HDR blok_hdr=ano eotf=sdr,pq,hlg metadata_typ1=ano max_cd=400 dv_vsvdb=ano hdr10plus_vsvdb=ano \
             rezimy_2160p=23.976,24,25,30 (H309)"
        );
        // TV bez HDR (len zvuk), bez rozšírenia, poškodené – nikdy pád
        let sdr = edid_hdr(&edid(&[audio]));
        assert_eq!(sdr, EdidHdr::default());
        assert!(riadok_edid(&sdr, &[]).starts_with("EDID_HDR blok_hdr=nie eotf=- "));
        assert_eq!(edid_hdr(&[0u8; 128]), EdidHdr::default());
        let mut zle = edid(&[hdr]);
        zle[128 + 4] = 0xFF; // blok dlhší ako zbytok
        let _ = edid_hdr(&zle);
        for n in 0..260 {
            let _ = edid_hdr(&edid(&[audio, hdr, dv])[..n.min(256)]);
        }
    }

    #[test]
    fn h309_rozhodnutie_hdr() {
        let tv = EdidHdr { blok: true, sdr: true, pq: true, ..EdidHdr::default() };
        assert_eq!(rozhodni(16, Some(&tv), true, true), (VystupHdr::Hdr10, "edid"));
        assert_eq!(rozhodni(1, Some(&tv), true, true), (VystupHdr::Sdr, "video_sdr"));
        assert_eq!(rozhodni(2, None, true, true), (VystupHdr::Sdr, "video_sdr"), "nevedno = SDR");
        assert_eq!(rozhodni(18, Some(&tv), true, true), (VystupHdr::AkoSdr, "tv_bez_hlg"));
        let starsia = EdidHdr { sdr: true, ..EdidHdr::default() };
        assert_eq!(rozhodni(16, Some(&starsia), true, true), (VystupHdr::AkoSdr, "tv_bez_pq"));
        assert_eq!(rozhodni(16, None, true, true), (VystupHdr::AkoSdr, "bez_edid"));
        assert_eq!(rozhodni(16, Some(&tv), false, true), (VystupHdr::AkoSdr, "jadro_bez_hdr_metadata"));
        assert_eq!(rozhodni(16, Some(&tv), true, false), (VystupHdr::AkoSdr, "hdr_vypnute"));
        let hlg = EdidHdr { hlg: true, ..tv };
        assert_eq!(rozhodni(18, Some(&hlg), true, true), (VystupHdr::Hlg, "edid"));
        assert_eq!(
            (VystupHdr::Hdr10.eotf(), VystupHdr::Hlg.eotf(), VystupHdr::AkoSdr.eotf()),
            (Some(2), Some(3), None)
        );
        assert_eq!(
            riadok_filmu(16, 9, Some(&starsia), VystupHdr::AkoSdr, "tv_bez_pq"),
            "FILM_HDR video=pq prenos=16 zakladne=9 edid_eotf=sdr vystup=sdr hdr=ako_sdr dovod=tv_bez_pq (H309)"
        );
        assert_eq!(
            riadok_filmu(16, 9, Some(&tv), VystupHdr::Hdr10, "edid"),
            "FILM_HDR video=pq prenos=16 zakladne=9 edid_eotf=sdr,pq vystup=hdr10 dovod=edid (H309)"
        );
    }

    #[test]
    fn h309_tv_bez_hdr() {
        let f = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let sdr_tv = EdidHdr { blok: false, sdr: true, ..EdidHdr::default() };
        let hdr_tv = EdidHdr { blok: true, sdr: true, pq: true, ..EdidHdr::default() };
        assert_eq!(tv_zobrazi_hdr(&f(&["hdr10"]), Some(&sdr_tv)), Some(false));
        assert_eq!(tv_zobrazi_hdr(&f(&["dv", "hdr10"]), Some(&sdr_tv)), Some(false));
        assert_eq!(tv_zobrazi_hdr(&f(&["hdr10plus"]), Some(&hdr_tv)), Some(true));
        assert_eq!(tv_zobrazi_hdr(&f(&["hlg"]), Some(&hdr_tv)), Some(false), "TV len PQ");
        assert_eq!(tv_zobrazi_hdr(&f(&[]), Some(&sdr_tv)), Some(true), "SDR verzia");
        assert_eq!(tv_zobrazi_hdr(&f(&["hdr10"]), None), None, "EDID nevedno – nič");
    }

    /// H325: Dolby Vision 8.4 (`dv` + `hlg`) rozhoduje HLG televízora, nie PQ.
    #[test]
    fn h325_dv84_je_hlg() {
        let f = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let len_pq = EdidHdr { blok: true, sdr: true, pq: true, ..EdidHdr::default() };
        let aj_hlg = EdidHdr { hlg: true, ..len_pq };
        assert_eq!(tv_zobrazi_hdr(&f(&["dv", "hlg"]), Some(&len_pq)), Some(false), "8.4 na TV bez HLG");
        assert_eq!(tv_zobrazi_hdr(&f(&["dv", "hlg"]), Some(&aj_hlg)), Some(true));
        assert_eq!(tv_zobrazi_hdr(&f(&["dv"]), Some(&len_pq)), Some(true), "7 a 8.1 = HDR10");
        assert_eq!(tv_zobrazi_hdr(&f(&["dv", "hdr10"]), Some(&len_pq)), Some(true));
    }

    /// H325: biela rozhrania 203 cd/m² = 58 % PQ a 75 % HLG (ITU-R BT.2408), čierna ostáva čierna, tabuľka rastie.
    #[test]
    fn h325_tabulka_osd() {
        let pq = tabulka_osd(2).expect("PQ");
        assert_eq!((pq[0], pq[255]), (0, 148), "0,5807 · 255");
        let hlg = tabulka_osd(3).expect("HLG");
        assert_eq!((hlg[0], hlg[255]), (0, 191), "0,75 · 255");
        for t in [&pq, &hlg] {
            assert!(t.windows(2).all(|w| w[0] <= w[1]), "monotónna");
            assert!(t[128] > 60 && t[128] < t[255], "stredná sivá čitateľná: {}", t[128]);
        }
        // PQ pre 100 cd/m² je 0,5081 (BT.2100) – vstup, ktorý dá 100 cd/m²: 255 · (100/203)^(1/2,4) ≈ 190
        assert!((pq[190] as i32 - 130).abs() <= 1, "{}", pq[190]);
        assert_eq!((tabulka_osd(0), tabulka_osd(1)), (None, None), "SDR a tradičné HDR bez zmeny");
        // body: nepriehľadný cez tabuľku, priehľadný bez zmeny, polopriehľadná biela = polovica prevedenej bielej
        assert_eq!(bod_osd([255, 255, 255, 255], &pq), [148, 148, 148, 255]);
        assert_eq!(bod_osd([0, 0, 0, 0], &pq), [0, 0, 0, 0]);
        assert_eq!(bod_osd([128, 128, 128, 128], &pq), [74, 74, 74, 128]);
        assert_eq!(bod_osd([0, 0, 0, 200], &pq), [0, 0, 0, 200], "tieň");
        // predvynásobený kanál nikdy nepresiahne priehľadnosť
        for a in 1..=255u8 {
            let b = bod_osd([a, a / 2, 0, a], &pq);
            assert!(b[0] <= a && b[1] <= a && b[3] == a, "{b:?}");
        }
    }

    #[test]
    fn h309_blob_hdr_output_metadata() {
        let b = blob_metadat(2, &StatickeMetadata::BT2020);
        assert_eq!(b.len(), 32, "sizeof(struct hdr_output_metadata)");
        assert_eq!(&b[..6], &[0, 0, 0, 0, 2, 0], "typ 1 (0), EOTF PQ, typ metadát 0");
        let u = |i: usize| u16::from_ne_bytes([b[i], b[i + 1]]);
        assert_eq!((u(6), u(8)), (8500, 39850), "zelená BT.2020");
        assert_eq!((u(18), u(20)), (15635, 16450), "D65");
        assert_eq!((u(22), u(24), u(26), u(28)), (1000, 50, 0, 0));
        assert_eq!(&b[30..], &[0, 0]);
    }
}
