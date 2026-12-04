//! **LATM a LOAS** – prenos AAC bez kontajnera MP4 (MPEG-TS `stream_type` 0x11, DVB, IPTV).
//!
//! Zdroj: syntaktické tabuľky podčasti 1.7 (`AudioSyncStream`, `AudioMuxElement`, `StreamMuxConfig`,
//! `PayloadLengthInfo`, `PayloadMux`, `LatmGetValue`) vo verejnej ukážke ISO/IEC 14496-3:2001/Cor 2:2004 na
//! standards.iteh.ai (len čítané, nič skopírované); RFC 6416 (LATM v RTP, význam polí) a typ média
//! `audio/MP4A-LATM` (IANA). Kód je vlastný.
//!
//! Podporené: `audioMuxVersion` 0 aj 1 (`audioMuxVersionA` = 0), jeden program a jedna vrstva, rovnaké časovanie
//! prúdov a `frameLengthType` 0 (dĺžka AU v `PayloadLengthInfo`) – tak vysielajú DVB a kodéry AAC. Iné
//! nastavenia → `MimoRozsahu` (prehrávanie ich nechá na vonkajší dekodér).

use orchidea_jadro::{Chyba, Vysledok};

use crate::bity::Bity;
use crate::konfiguracia::KonfiguraciaAac;

/// Synchronizačné slovo LOAS (11 b).
pub const SYNCHRONIZACIA_LOAS: u32 = 0x2B7;

/// Konfigurácia multiplexu (`StreamMuxConfig`) pre jeden program a jednu vrstvu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KonfiguraciaLatm {
    /// `audioMuxVersion` (0 alebo 1)
    pub verzia: u8,
    /// počet `PayloadMux` v prvku (`numSubFrames` + 1)
    pub podramcov: u8,
    pub asc: KonfiguraciaAac,
    /// `otherDataLenBits` (0 = iné údaje nie sú)
    pub inych_bitov: u64,
}

impl KonfiguraciaLatm {
    /// Výstupná frekvencia (pri SBR frekvencia SBR) a vzoriek na kanál v jednom prvku `AudioMuxElement`.
    pub fn frekvencia_a_vzoriek(&self) -> (u32, u32) {
        let na_ramec = self.asc.vzoriek_ramca() as u32 * if self.asc.sbr.is_some() { 2 } else { 1 };
        (self.asc.sbr.unwrap_or(self.asc.frekvencia), na_ramec * u32::from(self.podramcov))
    }
}

/// `LatmGetValue()`: 2 b počet ďalších bajtov − 1, potom bajty (MSB najprv).
fn hodnota_latm(b: &mut Bity) -> Vysledok<u64> {
    let n = b.citaj(2)?;
    let mut v = 0u64;
    for _ in 0..=n {
        v = (v << 8) | u64::from(b.citaj(8)?);
    }
    Ok(v)
}

fn mimo(co: &str) -> Chyba {
    Chyba::MimoRozsahu(format!("LATM: {co} zatiaľ nie"))
}

/// `StreamMuxConfig()`.
pub fn konfiguracia_multiplexu(b: &mut Bity) -> Vysledok<KonfiguraciaLatm> {
    let verzia = b.citaj(1)? as u8;
    if verzia == 1 && b.bit()? {
        return Err(mimo("audioMuxVersionA = 1"));
    }
    if verzia == 1 {
        hodnota_latm(b)?; // taraBufferFullness
    }
    let rovnake_casovanie = b.bit()?; // allStreamsSameTimeFraming
    let podramcov = b.citaj(6)? as u8 + 1;
    let programov = b.citaj(4)? + 1;
    let vrstiev = b.citaj(3)? + 1;
    if programov != 1 || vrstiev != 1 {
        return Err(mimo(&format!("{programov} programov × {vrstiev} vrstiev")));
    }
    // prvý program a vrstva: useSameConfig sa nečíta (0) → AudioSpecificConfig
    let asc = if verzia == 1 {
        let dlzka = hodnota_latm(b)? as usize;
        let zaciatok = b.poloha();
        let asc = KonfiguraciaAac::z_bitov(b, Some(zaciatok + dlzka))?;
        let precitane = b.poloha() - zaciatok;
        let zvysok = dlzka
            .checked_sub(precitane)
            .ok_or_else(|| Chyba::PoskodeneData("LATM: AudioSpecificConfig dlhšia než ascLen".into()))?;
        b.preskoc(zvysok)?; // fillBits
        asc
    } else {
        KonfiguraciaAac::z_bitov(b, None)?
    };
    if b.citaj(3)? != 0 {
        return Err(mimo("frameLengthType ≠ 0"));
    }
    b.preskoc(8)?; // latmBufferFullness
    if !rovnake_casovanie {
        return Err(mimo("rôzne časovanie prúdov"));
    }
    let mut inych_bitov = 0u64;
    if b.bit()? {
        if verzia == 1 {
            inych_bitov = hodnota_latm(b)?;
        } else {
            loop {
                let pokracuje = b.bit()?; // otherDataLenEsc
                inych_bitov = inych_bitov.saturating_mul(256) + u64::from(b.citaj(8)?);
                if !pokracuje {
                    break;
                }
            }
        }
    }
    if b.bit()? {
        b.preskoc(8)?; // crcCheckSum
    }
    Ok(KonfiguraciaLatm { verzia, podramcov, asc, inych_bitov })
}

/// Dĺžka rámca LOAS (`AudioSyncStream`: 11 b synchronizácia, 13 b `audioMuxLengthBytes`) vrátane 3 B hlavičky.
pub fn dlzka_loas(d: &[u8]) -> Option<usize> {
    if d.len() < 3 || d[0] != 0x56 || d[1] & 0xE0 != 0xE0 {
        return None;
    }
    Some(3 + ((((d[1] & 0x1F) as usize) << 8) | d[2] as usize))
}

/// Konfigurácia z rámca LOAS, ak ju rámec nesie (`useSameStreamMux` = 0); `None` = rámec používa predošlú.
pub fn konfiguracia_loas(d: &[u8]) -> Option<Vysledok<KonfiguraciaLatm>> {
    let n = dlzka_loas(d)?;
    let prvok = d.get(3..n.min(d.len()))?;
    let mut b = Bity::nove(prvok);
    match b.bit() {
        Ok(false) => Some(konfiguracia_multiplexu(&mut b)),
        Ok(true) => None,
        Err(e) => Some(Err(e)),
    }
}

/// Čítačka prvkov `AudioMuxElement(1)` jedného prúdu – pamätá si poslednú `StreamMuxConfig`.
#[derive(Debug, Default)]
pub struct Latm {
    konfiguracia: Option<KonfiguraciaLatm>,
}

impl Latm {
    pub fn nove() -> Latm {
        Latm::default()
    }

    pub fn konfiguracia(&self) -> Option<&KonfiguraciaLatm> {
        self.konfiguracia.as_ref()
    }

    /// Rozloží rámec LOAS (s 3 B hlavičkou): prístupové jednotky (`PayloadMux`, zarovnané na bajty) do `vystup`.
    /// Vráti `true`, keď rámec priniesol inú konfiguráciu než doteraz.
    pub fn rozober_loas(&mut self, ramec: &[u8], vystup: &mut Vec<Vec<u8>>) -> Vysledok<bool> {
        let n = dlzka_loas(ramec)
            .ok_or_else(|| Chyba::PoskodeneData("LOAS: chýba synchronizácia 0x2B7".into()))?;
        let prvok = ramec.get(3..n).ok_or_else(|| Chyba::PoskodeneData("LOAS: orezaný rámec".into()))?;
        self.rozober_prvok(prvok, vystup)
    }

    /// `AudioMuxElement(1)` bez hlavičky LOAS.
    pub fn rozober_prvok(&mut self, prvok: &[u8], vystup: &mut Vec<Vec<u8>>) -> Vysledok<bool> {
        let mut b = Bity::nove(prvok);
        let mut nova = false;
        if !b.bit()? {
            let k = konfiguracia_multiplexu(&mut b)?;
            nova = self.konfiguracia.as_ref() != Some(&k);
            self.konfiguracia = Some(k);
        }
        let k = self
            .konfiguracia
            .as_ref()
            .ok_or_else(|| Chyba::Chybajuce("LATM: prvok bez predošlej StreamMuxConfig".into()))?;
        vystup.clear();
        for _ in 0..k.podramcov {
            // PayloadLengthInfo: MuxSlotLengthBytes ako súčet bajtov, 255 = pokračuje
            let mut dlzka = 0usize;
            loop {
                let t = b.citaj(8)? as usize;
                dlzka += t;
                if t != 255 {
                    break;
                }
            }
            if dlzka > b.zostava() / 8 {
                return Err(Chyba::PoskodeneData(format!("LATM: AU {dlzka} B presahuje prvok")));
            }
            let mut au = Vec::with_capacity(dlzka);
            for _ in 0..dlzka {
                au.push(b.citaj(8)? as u8);
            }
            vystup.push(au);
        }
        b.preskoc(usize::try_from(k.inych_bitov).unwrap_or(usize::MAX))?; // otherDataBit
        Ok(nova)
    }
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    /// Zapisovač bitov pre skúšky.
    #[derive(Default)]
    pub(crate) struct Z {
        pub(crate) v: Vec<u8>,
        n: usize,
    }

    impl Z {
        pub(crate) fn pis(&mut self, h: u64, bitov: u32) -> &mut Z {
            for i in (0..bitov).rev() {
                if self.n.is_multiple_of(8) {
                    self.v.push(0);
                }
                if (h >> i) & 1 == 1 {
                    *self.v.last_mut().unwrap() |= 0x80 >> (self.n % 8);
                }
                self.n += 1;
            }
            self
        }

        pub(crate) fn bajty(&mut self, b: &[u8]) -> &mut Z {
            for &x in b {
                self.pis(u64::from(x), 8);
            }
            self
        }
    }

    /// LC 48 kHz stereo: AOT 2, index 3, kanály 2, GA 000.
    pub(crate) const ASC_LC: [(u64, u32); 4] = [(2, 5), (3, 4), (2, 4), (0, 3)];

    /// Rámec LOAS verzie 0 s konfiguráciou (alebo bez) a AU daných dĺžok.
    pub(crate) fn loas(s_konfiguraciou: bool, aus: &[Vec<u8>], inych: Option<u64>) -> Vec<u8> {
        let mut z = Z::default();
        z.pis(u64::from(!s_konfiguraciou), 1);
        if s_konfiguraciou {
            z.pis(0, 1).pis(1, 1).pis(aus.len() as u64 - 1, 6).pis(0, 4).pis(0, 3);
            for (h, n) in ASC_LC {
                z.pis(h, n);
            }
            z.pis(0, 3).pis(0xFF, 8);
            match inych {
                Some(n) => {
                    z.pis(1, 1).pis(0, 1).pis(n, 8);
                }
                None => {
                    z.pis(0, 1);
                }
            }
            z.pis(0, 1);
        }
        for au in aus {
            let mut d = au.len();
            while d >= 255 {
                z.pis(255, 8);
                d -= 255;
            }
            z.pis(d as u64, 8).bajty(au);
        }
        if let Some(n) = inych {
            z.pis(0, n as u32);
        }
        let mut r = vec![0x56, 0xE0 | (z.v.len() >> 8) as u8, z.v.len() as u8];
        r.extend_from_slice(&z.v);
        r
    }

    #[test]
    fn konfiguracia_a_jednotky() {
        let au1: Vec<u8> = (0..300u32).map(|i| i as u8).collect();
        let au2 = vec![0xAB; 7];
        let r = loas(true, &[au1.clone(), au2.clone()], Some(5));
        assert_eq!(dlzka_loas(&r), Some(r.len()));
        let k = konfiguracia_loas(&r).unwrap().unwrap();
        assert_eq!((k.verzia, k.podramcov, k.inych_bitov), (0, 2, 5));
        assert_eq!((k.asc.frekvencia, k.asc.konfiguracia_kanalov, k.asc.sbr), (48_000, 2, None));
        assert_eq!(k.frekvencia_a_vzoriek(), (48_000, 2048));
        let mut l = Latm::nove();
        let mut v = Vec::new();
        assert!(l.rozober_loas(&r, &mut v).unwrap(), "prvá konfigurácia je nová");
        assert_eq!(v, vec![au1.clone(), au2.clone()]);
        // ďalší rámec bez konfigurácie použije predošlú; rovnaká konfigurácia nie je „nová“
        let bez = loas(false, &[au2.clone(), au1.clone()], None);
        assert!(konfiguracia_loas(&bez).is_none());
        assert!(!l.rozober_loas(&bez, &mut v).unwrap());
        assert_eq!(v, vec![au2.clone(), au1.clone()]);
        assert!(!l.rozober_loas(&r, &mut v).unwrap());
        // bez predošlej konfigurácie sa rámec rozložiť nedá
        assert!(matches!(Latm::nove().rozober_loas(&bez, &mut v), Err(Chyba::Chybajuce(_))));
    }

    #[test]
    fn verzia_1_a_mimo_rozsahu() {
        // audioMuxVersion 1: taraBufferFullness a ascLen cez LatmGetValue, fillBits za konfiguráciou
        let mut z = Z::default();
        z.pis(0, 1).pis(1, 1).pis(0, 1).pis(0, 2).pis(0xFF, 8).pis(1, 1).pis(0, 6).pis(0, 4).pis(0, 3);
        z.pis(0, 2).pis(20, 8);
        for (h, n) in ASC_LC {
            z.pis(h, n);
        }
        z.pis(0b1010, 4); // fillBits (ascLen 20 − 16)
        z.pis(0, 3).pis(0xFF, 8).pis(0, 1).pis(0, 1);
        z.pis(2, 8).bajty(&[9, 8]);
        let mut l = Latm::nove();
        let mut v = Vec::new();
        l.rozober_prvok(&z.v, &mut v).unwrap();
        assert_eq!(v, vec![vec![9, 8]]);
        assert_eq!(l.konfiguracia().unwrap().verzia, 1);
        // dva programy → MimoRozsahu
        let mut z = Z::default();
        z.pis(0, 1).pis(0, 1).pis(1, 1).pis(0, 6).pis(1, 4).pis(0, 3);
        assert!(matches!(Latm::nove().rozober_prvok(&z.v, &mut v), Err(Chyba::MimoRozsahu(_))));
        // AU dlhšia než prvok
        let mut r = loas(true, &[vec![1; 10]], None);
        r.truncate(r.len() - 4);
        r[2] -= 4;
        assert!(matches!(Latm::nove().rozober_loas(&r, &mut v), Err(Chyba::PoskodeneData(_))));
        assert!(dlzka_loas(&[0x56, 0x00, 0x00]).is_none() && dlzka_loas(&[0xFF, 0xF1, 0]).is_none());
    }
}
