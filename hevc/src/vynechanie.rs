//! **Vynechanie obrazov pred cieľom presného posunu (vlákno B, 25. 12. 2026 – rýchlejšie pretáčanie, návrh P3
//! v `claude/b-pretacanie-rozbor.md`).** Pri presnom posune (HLS) dekodér dekóduje od kľúčovej snímky po cieľ
//! a snímky pred cieľom sa zahodia. Obraz, na ktorý sa žiadny ďalší obraz neodvoláva, sa pred cieľom nemusí
//! dekódovať vôbec – dekodér má menej práce (rýchlejší posun, chladnejšia krabička).
//!
//! H.265 (definícia „sub-layer non-reference picture“, tab. 7-1): obraz s typom NAL `TRAIL_N`, `TSA_N`, `STSA_N`,
//! `RADL_N` alebo `RASL_N` sa nepoužije na predikciu nasledujúcich obrazov **tej istej podvrstvy**; obrazy nižších
//! podvrstiev sa na vyššie neodvolávajú nikdy. Bezpečne vynechať sa teda dá len taký obraz v **najvyššej
//! podvrstve** (`TemporalId` = `sps_max_sub_layers_minus1`). Rezervované typy `RSV_VCL_N10/12/14` sa nevynechávajú.
//!
//! Prístupová jednotka s inou jednotkou NAL ako rez, oddeľovač (AUD), výplň (FD) a SEI sa **nevynecháva** – mohla
//! by niesť novú parametrickú sadu (VPS, SPS, PPS) alebo koniec sekvencie.

use crate::nal::{HlavickaNal, typ};

/// Typy NAL obrazov podvrstvy bez odkazu (H.265, tab. 7-1) – bez rezervovaných.
const BEZ_ODKAZU: [u8; 5] = [typ::TRAIL_N, 2 /* TSA_N */, 4 /* STSA_N */, typ::RADL_N, typ::RASL_N];

/// Dá sa prístupová jednotka (jednotky NAL jedného obrazu, s hlavičkou, bez štartovacích kódov) pred cieľom presného
/// posunu neposlať do dekodéra? `najvyssia_podvrstva` = `sps_max_sub_layers_minus1` aktívnej SPS (väčšie číslo
/// je bezpečné – nevynechá sa nič; menšie ako skutočné nie). Prázdna, poškodená alebo neznáma jednotka = `false`.
pub fn vynechatelna(jednotky: &[&[u8]], najvyssia_podvrstva: u8) -> bool {
    let mut obraz = false;
    for j in jednotky {
        let Ok(h) = HlavickaNal::citaj(j) else { return false };
        if h.vrstva != 0 {
            return false;
        }
        if h.je_vcl() {
            if !BEZ_ODKAZU.contains(&h.typ) || h.casova_vrstva != najvyssia_podvrstva {
                return false;
            }
            obraz = true;
        } else if !matches!(h.typ, typ::AUD | typ::FD | typ::PREFIX_SEI | typ::SUFFIX_SEI) {
            return false;
        }
    }
    obraz
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Hlavička NAL HEVC: typ, nuh_layer_id 0, TemporalId `tid` + 1 bajt obsahu.
    fn nal(t: u8, tid: u8) -> Vec<u8> {
        vec![t << 1, tid + 1, 0xAF]
    }

    #[test]
    fn obrazy_bez_odkazu_v_najvyssej_podvrstve() {
        let (aud, sei, sufix) = (nal(typ::AUD, 0), nal(typ::PREFIX_SEI, 0), nal(typ::SUFFIX_SEI, 0));
        // jedna podvrstva (najčastejšie): TRAIL_N s TemporalId 0 sa vynechať dá, TRAIL_R nie
        for t in [typ::TRAIL_N, 2, 4, typ::RADL_N, typ::RASL_N] {
            let r = nal(t, 0);
            assert!(vynechatelna(&[&aud, &sei, &r, &r, &sufix], 0), "typ {t}");
        }
        for t in [1, 3, 5, typ::RADL_R, typ::RASL_R, 10, 12, 14, typ::BLA_W_LP, typ::IDR_W_RADL, typ::CRA_NUT]
        {
            assert!(!vynechatelna(&[&aud, &nal(t, 0)], 0), "typ {t}");
        }
        // tri podvrstvy: TRAIL_N v podvrstve 0 alebo 1 môžu použiť vyššie podvrstvy – len podvrstva 2
        assert!(!vynechatelna(&[&nal(typ::TRAIL_N, 0)], 2));
        assert!(!vynechatelna(&[&nal(typ::TRAIL_N, 1)], 2));
        assert!(vynechatelna(&[&nal(typ::TRAIL_N, 2)], 2));
        // väčšia najvyššia podvrstva ako skutočná = nič sa nevynechá (bezpečné)
        assert!(!vynechatelna(&[&nal(typ::TRAIL_N, 0)], 6));
    }

    #[test]
    fn parametricke_sady_a_poskodene_nie() {
        let r = nal(typ::TRAIL_N, 0);
        for t in [typ::VPS, typ::SPS, typ::PPS, typ::EOS, typ::EOB, 41, 48] {
            assert!(!vynechatelna(&[&nal(t, 0), &r], 0), "typ {t}");
        }
        assert!(!vynechatelna(&[], 0), "prázdna");
        assert!(!vynechatelna(&[&nal(typ::AUD, 0), &nal(typ::PREFIX_SEI, 0)], 0), "bez obrazu");
        assert!(!vynechatelna(&[&[0x80, 0x01][..], &r], 0), "forbidden_zero_bit");
        assert!(!vynechatelna(&[&[0x00][..]], 0), "krátka");
        assert!(!vynechatelna(&[&[0x01, 0x09][..]], 0), "nuh_layer_id 1");
    }
}
