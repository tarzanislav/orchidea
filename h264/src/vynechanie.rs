//! **Vynechanie obrazov pred cieľom presného posunu (vlákno B, 25. 12. 2026 – rýchlejšie pretáčanie, návrh P3
//! v `claude/b-pretacanie-rozbor.md`).** Pri presnom posune (HLS) dekodér dekóduje od kľúčovej snímky po cieľ
//! a snímky pred cieľom sa zahodia. Obraz s `nal_ref_idc = 0` sa podľa ITU-T H.264 (7.4.1) nepoužije na
//! predikciu žiadneho ďalšieho obrazu – pred cieľom sa nemusí dekódovať vôbec (menej práce, chladnejšia krabička).
//! Vynechanie nevytvorí medzeru vo `frame_num` (číslo sa zvyšuje len po referenčných obrazoch, 7.4.3).
//!
//! Prístupová jednotka s inou jednotkou NAL ako rez (typ 1), oddeľovač (AUD), SEI a výplň sa **nevynecháva** –
//! mohla by niesť novú SPS alebo PPS, koniec sekvencie či rozšírenie SVC/MVC (mimo rozsahu). Obraz IDR je vždy
//! referenčný. Rezy s rozdelením dát (typy 2–4) sa nevynechávajú.

use crate::nal::{HlavickaNal, typ};

/// Dá sa prístupová jednotka (jednotky NAL jedného obrazu, s hlavičkou, bez štartovacích kódov) pred cieľom presného
/// posunu neposlať do dekodéra? Prázdna, poškodená alebo neznáma jednotka = `false`.
pub fn vynechatelna(jednotky: &[&[u8]]) -> bool {
    let mut obraz = false;
    for j in jednotky {
        let Ok(h) = HlavickaNal::citaj(j) else { return false };
        match h.typ {
            typ::REZ if h.ref_idc == 0 => obraz = true,
            typ::SEI | typ::AUD | typ::VYPLN => {}
            _ => return false,
        }
    }
    obraz
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn nal(ref_idc: u8, t: u8) -> Vec<u8> {
        vec![(ref_idc << 5) | t, 0x88, 0x80]
    }

    #[test]
    fn nereferencne_rezy() {
        let (aud, sei) = (nal(0, typ::AUD), nal(0, typ::SEI));
        let r = nal(0, typ::REZ);
        assert!(vynechatelna(&[&aud, &sei, &r, &r, &nal(0, typ::VYPLN)]));
        assert!(vynechatelna(&[&r]));
        for ref_idc in 1..=3 {
            assert!(!vynechatelna(&[&aud, &nal(ref_idc, typ::REZ)]), "nal_ref_idc {ref_idc}");
        }
        // jeden referenčný rez v jednotke = celá jednotka ostáva
        assert!(!vynechatelna(&[&r, &nal(2, typ::REZ)]));
        assert!(!vynechatelna(&[&nal(3, typ::IDR)]));
    }

    #[test]
    fn parametricke_sady_a_poskodene_nie() {
        let r = nal(0, typ::REZ);
        for t in [2, 3, 4, 7, 8, 10, 11, 13, 14, 15, 19, 20] {
            assert!(!vynechatelna(&[&nal(0, t), &r]), "typ {t}");
        }
        assert!(!vynechatelna(&[]), "prázdna");
        assert!(!vynechatelna(&[&nal(0, typ::AUD), &nal(0, typ::SEI)]), "bez obrazu");
        assert!(!vynechatelna(&[&[0x81][..]]), "forbidden_zero_bit");
        assert!(!vynechatelna(&[&[][..]]), "prázdna jednotka NAL");
    }
}
