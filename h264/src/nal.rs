//! Jednotky NAL H.264 (7.3.1, 7.4.1): hlavička jednej bajty `forbidden_zero_bit`, `nal_ref_idc`,
//! `nal_unit_type`. Tok Annex B a odstránenie bajtov ochrany proti emulácii sú rovnaké ako pri HEVC
//! ([`orchidea_hevc::jednotky_annex_b`], [`orchidea_hevc::rbsp`]).

use orchidea_jadro::{Chyba, Vysledok};

/// Typy jednotiek NAL (tab. 7-1), ktoré dekodér rozlišuje.
pub mod typ {
    /// rez obrazu, ktorý nie je IDR
    pub const REZ: u8 = 1;
    /// oddiel A rezu (dátové oddiely – profil Extended, nepodporované)
    pub const ODDIEL_A: u8 = 2;
    /// rez obrazu IDR
    pub const IDR: u8 = 5;
    pub const SEI: u8 = 6;
    pub const SPS: u8 = 7;
    pub const PPS: u8 = 8;
    /// oddeľovač prístupových jednotiek
    pub const AUD: u8 = 9;
    /// koniec sekvencie
    pub const EOS: u8 = 10;
    /// koniec toku
    pub const EOB: u8 = 11;
    pub const VYPLN: u8 = 12;
    pub const SPS_ROZSIRENIE: u8 = 13;
    /// predpona NAL (SVC, MVC) – základná vrstva ju ignoruje
    pub const PREDPONA: u8 = 14;
    pub const PODMNOZINA_SPS: u8 = 15;
    /// pomocný rez bez oddielov (alfa) – ignoruje sa
    pub const POMOCNY_REZ: u8 = 19;
    /// rez rozšírenia (SVC, MVC) – ignoruje sa
    pub const REZ_ROZSIRENIA: u8 = 20;
}

/// Hlavička jednotky NAL H.264.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlavickaNal {
    /// nal_ref_idc (0 = obraz nie je referenčný)
    pub ref_idc: u8,
    /// nal_unit_type
    pub typ: u8,
}

impl HlavickaNal {
    /// Prvý bajt jednotky NAL (bez štartovacieho kódu).
    pub fn citaj(nal: &[u8]) -> Vysledok<HlavickaNal> {
        let &b = nal.first().ok_or_else(|| Chyba::PoskodeneData("H.264: prázdna jednotka NAL".into()))?;
        if b & 0x80 != 0 {
            return Err(Chyba::PoskodeneData("H.264: forbidden_zero_bit = 1".into()));
        }
        Ok(HlavickaNal { ref_idc: (b >> 5) & 3, typ: b & 0x1F })
    }

    /// Rez obrazu (typ 1 alebo 5) – VCL, ktorú dekóduje základný profil.
    pub fn je_rez(&self) -> bool {
        matches!(self.typ, typ::REZ | typ::IDR)
    }

    /// IdrPicFlag.
    pub fn je_idr(&self) -> bool {
        self.typ == typ::IDR
    }

    /// Dĺžka hlavičky v bajtoch (rozšírené hlavičky typov 14, 20, 21 majú 3 bajty navyše).
    pub fn dlzka(&self) -> usize {
        if matches!(self.typ, 14 | 20 | 21) { 4 } else { 1 }
    }
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn hlavicka() {
        assert_eq!(HlavickaNal::citaj(&[0x67]).unwrap(), HlavickaNal { ref_idc: 3, typ: typ::SPS });
        assert_eq!(HlavickaNal::citaj(&[0x65]).unwrap(), HlavickaNal { ref_idc: 3, typ: typ::IDR });
        assert_eq!(HlavickaNal::citaj(&[0x01]).unwrap(), HlavickaNal { ref_idc: 0, typ: typ::REZ });
        assert!(HlavickaNal::citaj(&[0x41]).unwrap().je_rez());
        assert!(HlavickaNal::citaj(&[0xE5]).is_err());
        assert!(HlavickaNal::citaj(&[]).is_err());
    }
}
