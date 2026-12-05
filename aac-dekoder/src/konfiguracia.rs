//! **Konfigurácia dekodéra** – `AudioSpecificConfig` (MP4 `esds`, Matroska `CodecPrivate`, LATM) a hlavička ADTS.
//!
//! Zdroje: N2203 (FCD 14496-3, 1998 – R-AAC-1) pre `AudioSpecificConfig` a `GASpecificConfig`; RFC 6416 §7.3
//! a RFC 3640 (prenos v RTP, popis polí); signalizácia SBR a PS (HE-AAC – v N2203 ešte nie je) podľa
//! verejných 3GPP TS 26.401/26.402 **[H – overiť]**. Hlavička ADTS je rovnaká ako v `media::ramce`.
//!
//! Typy objektov (audioObjectType): 1 Main, 2 LC, 3 SSR, 4 LTP, 5 SBR, 29 PS; dekodér zatiaľ cieli na LC (2),
//! s SBR/PS (D4d, D4e) ako rozšírením LC.

use crate::bity::Bity;
use crate::tabulky::prvok;
use orchidea_jadro::{Chyba, Vysledok};

/// Vzorkovacie frekvencie podľa indexu 0–12 (13–14 vyhradené, 15 = frekvencia zapísaná za indexom).
pub const FREKVENCIE: [u32; 13] =
    [96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000, 7_350];

/// Typ objektu AAC Low Complexity.
pub const AOT_LC: u8 = 2;
/// Typ objektu SBR (HE-AAC v1, explicitná signalizácia).
pub const AOT_SBR: u8 = 5;
/// Typ objektu PS (HE-AAC v2, explicitná signalizácia).
pub const AOT_PS: u8 = 29;

/// Konfigurácia dekodéra AAC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KonfiguraciaAac {
    /// typ objektu jadra (AAC-LC = 2; pri explicitnom SBR/PS typ pod nimi)
    pub typ_objektu: u8,
    /// index frekvencie jadra (15 = frekvencia mimo tabuľky)
    pub index_frekvencie: u8,
    /// vzorkovacia frekvencia jadra (Hz)
    pub frekvencia: u32,
    /// channelConfiguration (0 = rozloženie v `program_config_element`)
    pub konfiguracia_kanalov: u8,
    /// `frameLengthFlag`: 960 namiesto 1024 vzoriek v rámci
    pub ramec_960: bool,
    /// SBR: `Some(výstupná frekvencia)` pri explicitnej alebo spätne kompatibilnej signalizácii
    pub sbr: Option<u32>,
    /// PS signalizované
    pub ps: bool,
    /// prvky z `program_config_element` v `GASpecificConfig` (pri `konfiguracia_kanalov` 0; inak prázdne):
    /// (`id_syn_ele` SCE / CPE / LFE, značka) v poradí predné, bočné, zadné, LFE – poradie kanálov výstupu
    pub pce: Vec<(u8, u8)>,
}

impl KonfiguraciaAac {
    /// Počet kanálov podľa channelConfiguration (1–7; 7 = 8 kanálov 7.1); pri 0 z PCE (ak bol v konfigurácii).
    pub fn kanalov(&self) -> Option<u8> {
        match self.konfiguracia_kanalov {
            1..=6 => Some(self.konfiguracia_kanalov),
            7 => Some(8),
            0 if !self.pce.is_empty() => u8::try_from(sirka_prvkov(&self.pce)).ok(),
            _ => None,
        }
    }

    /// Vzoriek na kanál v rámci jadra (1024 alebo 960).
    pub fn vzoriek_ramca(&self) -> usize {
        if self.ramec_960 { 960 } else { 1024 }
    }

    /// Výstupná frekvencia: pri SBR (HE-AAC) frekvencia SBR, inak frekvencia jadra.
    pub fn vystupna_frekvencia(&self) -> u32 {
        self.sbr.unwrap_or(self.frekvencia)
    }

    /// Vzoriek na kanál a rámec na výstupe (pri SBR dvojnásobok rámca jadra; v režime „downsampled“, keď je
    /// frekvencia SBR rovná jadru, rámec jadra).
    pub fn vzoriek_vystupu(&self) -> usize {
        self.vzoriek_ramca() * if self.sbr == Some(2 * self.frekvencia) { 2 } else { 1 }
    }

    /// Z hlavičky ADTS (aspoň 7 bajtov): profil + 1 = typ objektu (ADTS nesie len Main, LC, SSR, LTP).
    pub fn z_adts(h: &[u8]) -> Vysledok<KonfiguraciaAac> {
        if h.len() < 7 || h[0] != 0xFF || h[1] & 0xF6 != 0xF0 {
            return Err(Chyba::PoskodeneData("ADTS: chýba synchronizácia".into()));
        }
        let profil = h[2] >> 6;
        let index = (h[2] >> 2) & 0xF;
        let kanaly = ((h[2] & 1) << 2) | (h[3] >> 6);
        let frekvencia = *FREKVENCIE
            .get(index as usize)
            .ok_or_else(|| Chyba::PoskodeneData(format!("ADTS: index frekvencie {index}")))?;
        Ok(KonfiguraciaAac {
            typ_objektu: profil + 1,
            index_frekvencie: index,
            frekvencia,
            konfiguracia_kanalov: kanaly,
            ramec_960: false,
            sbr: None,
            ps: false,
            pce: Vec::new(),
        })
    }

    /// `AudioSpecificConfig`.
    pub fn z_asc(d: &[u8]) -> Vysledok<KonfiguraciaAac> {
        KonfiguraciaAac::z_bitov(&mut Bity::nove(d), Some(d.len() * 8))
    }

    /// `AudioSpecificConfig` od polohy čítačky (LATM: v `StreamMuxConfig`). `koniec` = poloha konca konfigurácie
    /// v bitoch, ak je známa – len vtedy sa za jadrom hľadá spätne kompatibilná signalizácia SBR/PS (LATM verzie 0
    /// dĺžku nemá).
    pub fn z_bitov(b: &mut Bity, koniec: Option<usize>) -> Vysledok<KonfiguraciaAac> {
        let zostava = |b: &Bity| koniec.map_or(0, |k| k.saturating_sub(b.poloha()));
        let b = &mut *b;
        let mut typ = typ_objektu(b)?;
        let (index, frekvencia) = citaj_frekvenciu(b)?;
        let konfiguracia_kanalov = b.citaj(4)? as u8;
        let mut sbr = None;
        let mut ps = false;
        if typ == AOT_SBR || typ == AOT_PS {
            // explicitná signalizácia (hierarchická): frekvencia výstupu SBR, potom typ jadra
            ps = typ == AOT_PS;
            sbr = Some(citaj_frekvenciu(b)?.1);
            typ = typ_objektu(b)?;
        }
        let mut k = KonfiguraciaAac {
            typ_objektu: typ,
            index_frekvencie: index,
            frekvencia,
            konfiguracia_kanalov,
            ramec_960: false,
            sbr,
            ps,
            pce: Vec::new(),
        };
        match typ {
            1..=4 | 6 | 7 | 17 | 19..=23 => {
                // GASpecificConfig
                k.ramec_960 = b.bit()?;
                if b.bit()? {
                    b.preskoc(14)?; // coreCoderDelay
                }
                let rozsirenie = b.bit()?;
                if konfiguracia_kanalov == 0 {
                    // N2203 kap. 1.2 (TFSpecificConfig): PCE nasleduje hneď za príznakmi
                    k.pce = citaj_pce(b)?;
                    if k.pce.is_empty() {
                        return Err(Chyba::PoskodeneData("AAC: program_config_element bez kanálov".into()));
                    }
                }
                if typ == 6 || typ == 20 {
                    b.preskoc(3)?; // layerNr
                }
                if rozsirenie {
                    if typ == 22 {
                        b.preskoc(16)?;
                    }
                    if matches!(typ, 17 | 19 | 20 | 23) {
                        b.preskoc(3)?;
                    }
                    b.preskoc(1)?; // extensionFlag3
                }
            }
            t => return Err(Chyba::MimoRozsahu(format!("AAC: typ objektu {t} nie je AAC (GA)"))),
        }
        if matches!(typ, 17 | 19..=27 | 39) {
            b.preskoc(2)?; // epConfig
        }
        // spätne kompatibilná signalizácia SBR/PS za konfiguráciou jadra (syncExtensionType 0x2B7, 0x548) [H]
        if sbr.is_none() && zostava(b) >= 16 && b.pozri(11)? == 0x2B7 {
            b.preskoc(11)?;
            if typ_objektu(b)? == AOT_SBR && b.bit()? {
                k.sbr = Some(citaj_frekvenciu(b)?.1);
                if zostava(b) >= 12 && b.citaj(11)? == 0x548 {
                    k.ps = b.bit()?;
                }
            }
        }
        Ok(k)
    }
}

impl KonfiguraciaAac {
    /// Zapíše `AudioSpecificConfig` (jadro GA, explicitná signalizácia SBR/PS) – pre stopu LATM, ktorá ju má len
    /// vnútri toku. [`KonfiguraciaAac::z_asc`] z nej prečíta tú istú konfiguráciu.
    pub fn na_asc(&self) -> Vec<u8> {
        let mut z = Zapis::default();
        let typ = |z: &mut Zapis, t: u8| {
            if t >= 32 {
                z.pis(31, 5);
                z.pis(u32::from(t - 32), 6);
            } else {
                z.pis(u32::from(t), 5);
            }
        };
        let frekvencia = |z: &mut Zapis, i: u8, f: u32| match FREKVENCIE.get(i as usize) {
            Some(&x) if x == f => z.pis(u32::from(i), 4),
            _ => match FREKVENCIE.iter().position(|&x| x == f) {
                Some(j) => z.pis(j as u32, 4),
                None => {
                    z.pis(15, 4);
                    z.pis(f, 24);
                }
            },
        };
        match self.sbr {
            Some(f_sbr) => {
                typ(&mut z, if self.ps { AOT_PS } else { AOT_SBR });
                frekvencia(&mut z, self.index_frekvencie, self.frekvencia);
                z.pis(u32::from(self.konfiguracia_kanalov), 4);
                frekvencia(&mut z, 15, f_sbr);
                typ(&mut z, self.typ_objektu);
            }
            None => {
                typ(&mut z, self.typ_objektu);
                frekvencia(&mut z, self.index_frekvencie, self.frekvencia);
                z.pis(u32::from(self.konfiguracia_kanalov), 4);
            }
        }
        // GASpecificConfig: frameLengthFlag, dependsOnCoreCoder = 0, extensionFlag = 0
        z.pis(u32::from(self.ramec_960), 1);
        z.pis(0, 2);
        z.bajty()
    }
}

/// Zapisovač bitov (MSB najprv) pre [`KonfiguraciaAac::na_asc`].
#[derive(Default)]
struct Zapis {
    bajty: Vec<u8>,
    bitov: usize,
}

impl Zapis {
    fn pis(&mut self, hodnota: u32, n: u32) {
        for i in (0..n).rev() {
            if self.bitov.is_multiple_of(8) {
                self.bajty.push(0);
            }
            if (hodnota >> i) & 1 == 1 {
                *self.bajty.last_mut().expect("bajt je pridaný") |= 0x80 >> (self.bitov % 8);
            }
            self.bitov += 1;
        }
    }

    fn bajty(self) -> Vec<u8> {
        self.bajty
    }
}

/// Počet kanálov prvkov (CPE = 2, inak 1).
pub fn sirka_prvkov(prvky: &[(u8, u8)]) -> usize {
    prvky.iter().map(|&(typ, _)| if typ == prvok::CPE { 2 } else { 1 }).sum()
}

/// `program_config_element` (N2203 tab. 1-15): prečíta celý prvok a vráti zvukové prvky (`id_syn_ele`, značka)
/// v poradí predné, bočné, zadné (SCE alebo CPE) a LFE (kap. 2.2.2.1: tak idú kanály). Zarovnanie pred
/// komentárom je voči začiatku čítačky.
pub fn citaj_pce(b: &mut Bity) -> Vysledok<Vec<(u8, u8)>> {
    b.preskoc(4 + 2 + 4)?; // element_instance_tag, profile, sampling_frequency_index
    let predne = b.citaj(4)? as usize;
    let bocne = b.citaj(4)? as usize;
    let zadne = b.citaj(4)? as usize;
    let lfe = b.citaj(2)? as usize;
    let data = b.citaj(3)? as usize;
    let cc = b.citaj(4)? as usize;
    for _ in 0..2 {
        if b.bit()? {
            b.preskoc(4)?; // mono / stereo mixdown
        }
    }
    if b.bit()? {
        b.preskoc(3)?; // matrix_mixdown_idx, pseudo_surround_enable
    }
    let mut prvky = Vec::with_capacity(predne + bocne + zadne + lfe);
    for _ in 0..predne + bocne + zadne {
        let typ = if b.bit()? { prvok::CPE } else { prvok::SCE };
        prvky.push((typ, b.citaj(4)? as u8));
    }
    for _ in 0..lfe {
        prvky.push((prvok::LFE, b.citaj(4)? as u8));
    }
    b.preskoc(4 * data + 5 * cc)?;
    b.zarovnaj();
    let komentar = b.citaj(8)? as usize;
    b.preskoc(8 * komentar)?;
    Ok(prvky)
}

/// `GetAudioObjectType()`: 5 bitov, 31 = 32 + ďalších 6 bitov.
fn typ_objektu(b: &mut Bity) -> Vysledok<u8> {
    let t = b.citaj(5)? as u8;
    Ok(if t == 31 { 32 + b.citaj(6)? as u8 } else { t })
}

/// Index frekvencie a frekvencia (index 15 = 24-bitová frekvencia za ním).
fn citaj_frekvenciu(b: &mut Bity) -> Vysledok<(u8, u32)> {
    let i = b.citaj(4)? as u8;
    let f = match i {
        15 => b.citaj(24)?,
        13 | 14 => return Err(Chyba::PoskodeneData(format!("AAC: vyhradený index frekvencie {i}"))),
        _ => FREKVENCIE[i as usize],
    };
    if f == 0 {
        return Err(Chyba::PoskodeneData("AAC: frekvencia 0".into()));
    }
    Ok((i, f))
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Zapisovač bitov pre skúšky.
    fn bity(polia: &[(u32, u32)]) -> Vec<u8> {
        let mut v = Vec::new();
        let mut n = 0usize;
        for &(hodnota, sirka) in polia {
            for i in (0..sirka).rev() {
                if n.is_multiple_of(8) {
                    v.push(0);
                }
                *v.last_mut().unwrap() |= (((hodnota >> i) & 1) as u8) << (7 - n % 8);
                n += 1;
            }
        }
        v
    }

    #[test]
    fn asc_lc_stereo_44k() {
        // 0x12 0x10: LC, 44,1 kHz, 2 kanály, GASpecificConfig 000 (RFC 6416, príklady konfigurácie)
        let k = KonfiguraciaAac::z_asc(&[0x12, 0x10]).unwrap();
        assert_eq!((k.typ_objektu, k.frekvencia, k.kanalov(), k.vzoriek_ramca()), (2, 44_100, Some(2), 1024));
        assert_eq!((k.sbr, k.ps), (None, false));
        let k = KonfiguraciaAac::z_asc(&bity(&[(2, 5), (3, 4), (1, 4), (1, 1), (0, 1), (0, 1)])).unwrap();
        assert_eq!((k.frekvencia, k.kanalov(), k.vzoriek_ramca()), (48_000, Some(1), 960));
        let k = KonfiguraciaAac::z_asc(&bity(&[(2, 5), (15, 4), (37_800, 24), (7, 4), (0, 3)])).unwrap();
        assert_eq!((k.index_frekvencie, k.frekvencia, k.kanalov()), (15, 37_800, Some(8)));
    }

    #[test]
    fn asc_he_aac() {
        // explicitná: SBR (5), jadro 24 kHz stereo, výstup 48 kHz, jadro LC
        let k = KonfiguraciaAac::z_asc(&bity(&[(5, 5), (6, 4), (2, 4), (3, 4), (2, 5), (0, 3)])).unwrap();
        assert_eq!((k.typ_objektu, k.frekvencia, k.sbr, k.ps), (2, 24_000, Some(48_000), false));
        let k = KonfiguraciaAac::z_asc(&bity(&[(29, 5), (6, 4), (1, 4), (3, 4), (2, 5), (0, 3)])).unwrap();
        assert_eq!((k.kanalov(), k.sbr, k.ps), (Some(1), Some(48_000), true));
        // spätne kompatibilná: LC 22,05 kHz + 0x2B7, SBR, 44,1 kHz, 0x548, PS
        let k = KonfiguraciaAac::z_asc(&bity(&[
            (2, 5),
            (7, 4),
            (2, 4),
            (0, 3),
            (0x2B7, 11),
            (5, 5),
            (1, 1),
            (4, 4),
            (0x548, 11),
            (1, 1),
        ]))
        .unwrap();
        assert_eq!((k.typ_objektu, k.frekvencia, k.sbr, k.ps), (2, 22_050, Some(44_100), true));
    }

    #[test]
    fn asc_chyby_a_adts() {
        assert!(KonfiguraciaAac::z_asc(&[0x12]).is_err(), "krátke");
        assert!(
            KonfiguraciaAac::z_asc(&bity(&[(2, 5), (13, 4), (2, 4), (0, 3)])).is_err(),
            "vyhradený index"
        );
        // channelConfiguration 0: PCE s jedným predným CPE a jedným LFE = 3 kanály
        let pce =
            [(0, 4), (1, 2), (4, 4), (1, 4), (0, 4), (0, 4), (1, 2), (0, 3), (0, 4), (0, 1), (0, 1), (0, 1)];
        let mut polia = vec![(2, 5), (4, 4), (0, 4), (0, 3)];
        polia.extend(pce);
        polia.extend([(1, 1), (0, 4), (0, 4), (0, 5), (0, 8)]);
        let k = KonfiguraciaAac::z_asc(&bity(&polia)).unwrap();
        assert_eq!((k.konfiguracia_kanalov, k.kanalov()), (0, Some(3)));
        assert_eq!(k.pce, vec![(prvok::CPE, 0), (prvok::LFE, 0)]);
        // PCE bez prvkov
        let mut prazdny = vec![(2, 5), (4, 4), (0, 4), (0, 3)];
        prazdny.extend([
            (0, 4),
            (1, 2),
            (4, 4),
            (0, 4),
            (0, 4),
            (0, 4),
            (0, 2),
            (0, 3),
            (0, 4),
            (0, 1),
            (0, 1),
            (0, 1),
        ]);
        prazdny.extend([(0, 6), (0, 8)]);
        assert!(matches!(KonfiguraciaAac::z_asc(&bity(&prazdny)), Err(Chyba::PoskodeneData(_))));
        assert!(matches!(
            KonfiguraciaAac::z_asc(&bity(&[(8, 5), (4, 4), (2, 4), (0, 3)])),
            Err(Chyba::MimoRozsahu(_))
        ));
        // ADTS: MPEG-4, LC, 48 kHz, 2 kanály
        let k = KonfiguraciaAac::z_adts(&[0xFF, 0xF1, 0x4C, 0x80, 0x2E, 0x7F, 0xFC]).unwrap();
        assert_eq!((k.typ_objektu, k.frekvencia, k.kanalov()), (2, 48_000, Some(2)));
        assert!(KonfiguraciaAac::z_adts(&[0xFF, 0xF1, 0x4C]).is_err());
    }

    #[test]
    fn zapis_asc_tam_a_spat() {
        let lc = KonfiguraciaAac {
            typ_objektu: AOT_LC,
            index_frekvencie: 3,
            frekvencia: 48_000,
            konfiguracia_kanalov: 2,
            ramec_960: false,
            sbr: None,
            ps: false,
            pce: Vec::new(),
        };
        assert_eq!(lc.na_asc(), vec![0x11, 0x90]);
        let ine = [
            lc.clone(),
            KonfiguraciaAac { sbr: Some(48_000), index_frekvencie: 6, frekvencia: 24_000, ..lc.clone() },
            KonfiguraciaAac {
                sbr: Some(44_100),
                ps: true,
                index_frekvencie: 7,
                frekvencia: 22_050,
                konfiguracia_kanalov: 1,
                ..lc.clone()
            },
            KonfiguraciaAac { index_frekvencie: 15, frekvencia: 50_000, ramec_960: true, ..lc.clone() },
        ];
        for k in ine {
            assert_eq!(KonfiguraciaAac::z_asc(&k.na_asc()).unwrap(), k, "{:02X?}", k.na_asc());
        }
    }
}
