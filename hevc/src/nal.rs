//! Jednotky NAL – rozdelenie toku Annex B, hlavička a odstránenie ochrany proti emulácii (H.265, kap. 7.3.1, B.2).

use orchidea_jadro::{Chyba, Vysledok};

/// Typy jednotiek NAL (H.265, tab. 7-1), ktoré rozbor potrebuje.
pub mod typ {
    pub const TRAIL_N: u8 = 0;
    pub const RADL_N: u8 = 6;
    pub const RADL_R: u8 = 7;
    pub const RASL_N: u8 = 8;
    pub const RASL_R: u8 = 9;
    pub const BLA_W_LP: u8 = 16;
    pub const BLA_N_LP: u8 = 18;
    pub const IDR_W_RADL: u8 = 19;
    pub const IDR_N_LP: u8 = 20;
    pub const CRA_NUT: u8 = 21;
    pub const RSV_IRAP_23: u8 = 23;
    pub const VPS: u8 = 32;
    pub const SPS: u8 = 33;
    pub const PPS: u8 = 34;
    pub const AUD: u8 = 35;
    pub const EOS: u8 = 36;
    pub const EOB: u8 = 37;
    pub const FD: u8 = 38;
    pub const PREFIX_SEI: u8 = 39;
    pub const SUFFIX_SEI: u8 = 40;
}

/// Hlavička jednotky NAL (2 bajty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlavickaNal {
    pub typ: u8,
    pub vrstva: u8,
    pub casova_vrstva: u8,
}

impl HlavickaNal {
    pub fn citaj(nal: &[u8]) -> Vysledok<HlavickaNal> {
        if nal.len() < 2 {
            return Err(Chyba::PoskodeneData("HEVC: jednotka NAL kratšia ako hlavička".into()));
        }
        if nal[0] & 0x80 != 0 {
            return Err(Chyba::PoskodeneData("HEVC: forbidden_zero_bit = 1".into()));
        }
        let casova = nal[1] & 7;
        if casova == 0 {
            return Err(Chyba::PoskodeneData("HEVC: nuh_temporal_id_plus1 = 0".into()));
        }
        Ok(HlavickaNal {
            typ: (nal[0] >> 1) & 0x3f,
            vrstva: ((nal[0] & 1) << 5) | (nal[1] >> 3),
            casova_vrstva: casova - 1,
        })
    }

    /// Kódovaný rez obrazu (VCL)?
    pub fn je_vcl(&self) -> bool {
        self.typ < 32
    }

    /// Obraz s náhodným prístupom (IRAP: BLA, IDR, CRA)?
    pub fn je_irap(&self) -> bool {
        (typ::BLA_W_LP..=typ::RSV_IRAP_23).contains(&self.typ)
    }

    pub fn je_idr(&self) -> bool {
        self.typ == typ::IDR_W_RADL || self.typ == typ::IDR_N_LP
    }
}

/// Jednotky NAL toku Annex B (bez štartovacích kódov, s hlavičkou). Nuly na konci jednotky
/// (trailing_zero_8bits) sa odstránia.
pub fn jednotky_annex_b(tok: &[u8]) -> Vec<&[u8]> {
    let mut zaciatky = Vec::new();
    let mut i = 0;
    while i + 3 <= tok.len() {
        if tok[i] == 0 && tok[i + 1] == 0 && tok[i + 2] == 1 {
            zaciatky.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut jednotky = Vec::with_capacity(zaciatky.len());
    for (k, &z) in zaciatky.iter().enumerate() {
        let mut koniec = zaciatky.get(k + 1).map_or(tok.len(), |&d| d - 3);
        while koniec > z && tok[koniec - 1] == 0 {
            koniec -= 1;
        }
        if koniec > z {
            jednotky.push(&tok[z..koniec]);
        }
    }
    jednotky
}

/// **B 25. 12. 2026:** jednotky NAL prístupovej jednotky s poľom dĺžky pred každou (MP4 a Matroska – `avcC`,
/// `hvcC`; `dlzka_pola` 1, 2 alebo 4 bajty, big-endian). `None` pri inej dĺžke poľa, jednotke za koncom dát
/// alebo prázdnej jednotke.
pub fn jednotky_s_dlzkou(au: &[u8], dlzka_pola: usize) -> Option<Vec<&[u8]>> {
    if !matches!(dlzka_pola, 1 | 2 | 4) {
        return None;
    }
    let mut v = Vec::new();
    let mut i = 0;
    while i < au.len() {
        let pole = au.get(i..i + dlzka_pola)?;
        let n = pole.iter().fold(0usize, |a, &b| (a << 8) | usize::from(b));
        i += dlzka_pola;
        let j = au.get(i..i.checked_add(n)?)?;
        if j.is_empty() {
            return None;
        }
        v.push(j);
        i += n;
    }
    Some(v)
}

/// RBSP z obsahu jednotky NAL za hlavičkou: odstráni bajty emulation_prevention_three_byte (00 00 03).
pub fn rbsp(telo: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(telo.len());
    let mut nuly = 0;
    for &b in telo {
        if nuly >= 2 && b == 3 {
            nuly = 0;
            continue;
        }
        nuly = if b == 0 { nuly + 1 } else { 0 };
        v.push(b);
    }
    v
}

/// Polohy bajtov emulation_prevention_three_byte v `telo` (indexy v `telo`, vzostupne) – tie, ktoré [`rbsp`]
/// vynechá.
pub fn ochranne_bajty(telo: &[u8]) -> Vec<usize> {
    let mut v = Vec::new();
    let mut nuly = 0;
    for (i, &b) in telo.iter().enumerate() {
        if nuly >= 2 && b == 3 {
            nuly = 0;
            v.push(i);
            continue;
        }
        nuly = if b == 0 { nuly + 1 } else { 0 };
    }
    v
}

/// Začiatky podprúdov (dlaždice, riadky WPP) v RBSP rezu: dáta rezu začínajú v RBSP na bajte `zaciatok_dat`
/// (za hlavičkou), `vstupne_body` sú dĺžky podprúdov v bajtoch tela jednotky NAL **vrátane** ochranných bajtov
/// (7.4.7.1), `ochranne` ich polohy v tele ([`ochranne_bajty`]). Vráti začiatok podprúdu 1, 2, … v RBSP.
pub fn zaciatky_podprudov(zaciatok_dat: usize, vstupne_body: &[u32], ochranne: &[usize]) -> Vec<usize> {
    // poloha v tele pre bajt RBSP p: každý ochranný bajt pred ním posunie polohu o 1
    let mut x = zaciatok_dat;
    for &r in ochranne {
        if r <= x {
            x += 1;
        } else {
            break;
        }
    }
    let mut v = Vec::with_capacity(vstupne_body.len());
    for &d in vstupne_body {
        x += d as usize;
        v.push(x - ochranne.partition_point(|&r| r < x));
    }
    v
}

#[cfg(test)]
mod testy {
    use super::*;

    /// **B 25. 12.:** jednotky s poľom dĺžky 1, 2 a 4 bajty; zlá dĺžka, jednotka za koncom a prázdna = `None`.
    #[test]
    fn jednotky_s_dlzkou_pola() {
        let au = [0, 0, 0, 2, 0x40, 0x01, 0, 0, 0, 3, 0x02, 0x01, 0xAA];
        assert_eq!(jednotky_s_dlzkou(&au, 4).unwrap(), [&[0x40, 0x01][..], &[0x02, 0x01, 0xAA][..]]);
        assert_eq!(jednotky_s_dlzkou(&[0, 2, 9, 9, 0, 1, 7], 2).unwrap(), [&[9, 9][..], &[7][..]]);
        assert_eq!(jednotky_s_dlzkou(&[1, 5], 1).unwrap(), [&[5][..]]);
        assert!(jednotky_s_dlzkou(&[], 4).unwrap().is_empty());
        assert_eq!(jednotky_s_dlzkou(&au, 3), None);
        assert_eq!(jednotky_s_dlzkou(&[0, 0, 0, 9, 1], 4), None);
        assert_eq!(jednotky_s_dlzkou(&[0, 0, 0], 4), None);
        assert_eq!(jednotky_s_dlzkou(&[0, 0, 0, 0], 4), None);
    }

    /// Začiatky podprúdov v RBSP sa zhodujú s polohou bajtov po odstránení ochranných bajtov.
    #[test]
    fn podprudy_cez_ochranne_bajty() {
        // telo: hlavička 2 B | podprúd 0: 00 00 03 01 AA | podprúd 1: 00 00 03 00 BB | podprúd 2: CC
        let telo = [0x11, 0x22, 0, 0, 3, 1, 0xAA, 0, 0, 3, 0, 0xBB, 0xCC];
        let o = ochranne_bajty(&telo);
        assert_eq!(o, vec![4, 9]);
        let r = rbsp(&telo);
        assert_eq!(r, vec![0x11, 0x22, 0, 0, 1, 0xAA, 0, 0, 0, 0xBB, 0xCC]);
        let z = zaciatky_podprudov(2, &[5, 5], &o);
        assert_eq!(z, vec![6, 10]);
        assert_eq!((r[z[0]], r[z[1]]), (0, 0xCC));
        // ochranný bajt v hlavičke posunie začiatok dát
        let telo = [0, 0, 3, 1, 0xAA, 0xBB];
        let o = ochranne_bajty(&telo);
        assert_eq!(zaciatky_podprudov(3, &[1], &o), vec![4]);
        assert_eq!(rbsp(&telo)[4], 0xBB);
    }

    #[test]
    fn annex_b_a_ochrana() {
        let tok = [0, 0, 0, 1, 0x40, 0x01, 0xAA, 0, 0, 3, 1, 0, 0, 1, 0x42, 0x01, 0xBB, 0, 0];
        let j = jednotky_annex_b(&tok);
        assert_eq!(j.len(), 2);
        assert_eq!(j[0], &[0x40, 0x01, 0xAA, 0, 0, 3, 1]);
        assert_eq!(j[1], &[0x42, 0x01, 0xBB]);
        let h = HlavickaNal::citaj(j[0]).unwrap();
        assert_eq!((h.typ, h.vrstva, h.casova_vrstva), (typ::VPS, 0, 0));
        assert_eq!(rbsp(&j[0][2..]), vec![0xAA, 0, 0, 1]);
        assert!(HlavickaNal::citaj(&[0x40, 0x00]).is_err());
        assert!(HlavickaNal::citaj(&[0x26, 0x01]).unwrap().je_idr());
        assert!(HlavickaNal::citaj(&[0x2A, 0x01]).unwrap().je_irap());
    }
}
