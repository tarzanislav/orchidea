//! Kontrolný súčet CRC-32 (ISO 3309, IEEE 802.3) – ten istý v PNG, ZIP, GZIP aj Ethernete: mnohočlen 0x04C11DB7
//! v obrátenom poradí bitov 0xEDB88320, počiatočná hodnota a záverečný XOR 0xFFFFFFFF.
//!
//! Počíta sa po ôsmich bajtoch naraz (osem tabuliek spočítaných pri preklade): na jeden bajt pripadne jedno
//! čítanie tabuľky bez závislosti na predchádzajúcom bajte, procesor tak spracuje viac bajtov súbežne – menej
//! práce na bajt, chladnejší procesor. Výsledok je bit po bite rovnaký ako pri výpočte po jednom bajte.
//!
//! Zdroj: pôvodne `orchidea-formaty` (`kontrola.rs`), presunuté v H423.

/// Mnohočlen CRC-32 (IEEE 802.3) v obrátenom poradí bitov.
pub const MNOHOCLEN: u32 = 0xEDB8_8320;

/// Osem tabuliek: `T[0]` je bežná tabuľka po bajtoch, `T[k][n]` je CRC bajtu `n` posunutého o `k` bajtov.
const T: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { MNOHOCLEN ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][n] = c;
        n += 1;
    }
    let mut k = 1;
    while k < 8 {
        let mut n = 0;
        while n < 256 {
            let p = t[k - 1][n];
            t[k][n] = (p >> 8) ^ t[0][(p & 0xFF) as usize];
            n += 1;
        }
        k += 1;
    }
    t
};

/// Surový krok CRC-32: spracuje `data` zo stavu registra `c` **bez** počiatočnej a záverečnej negácie.
///
/// Pre bežný CRC-32 použi [`crc32`] alebo [`Crc32`]; surový tvar potrebujú formáty, ktoré negáciu vynechávajú
/// (napríklad kontrolný súčet súborového systému F2FS – `f2fs_cal_crc32` začína hodnotou `F2FS_SUPER_MAGIC`).
pub fn pokracuj(mut c: u32, data: &[u8]) -> u32 {
    let mut kusy = data.chunks_exact(8);
    for k in &mut kusy {
        let a = c ^ u32::from_le_bytes([k[0], k[1], k[2], k[3]]);
        c = T[7][(a & 0xFF) as usize]
            ^ T[6][((a >> 8) & 0xFF) as usize]
            ^ T[5][((a >> 16) & 0xFF) as usize]
            ^ T[4][(a >> 24) as usize]
            ^ T[3][k[4] as usize]
            ^ T[2][k[5] as usize]
            ^ T[1][k[6] as usize]
            ^ T[0][k[7] as usize];
    }
    for &b in kusy.remainder() {
        c = T[0][((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c
}

/// Priebežný výpočet CRC-32 (pre údaje po častiach, napríklad typ a obsah kúska PNG alebo prúd zo ZIP).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Crc32::novy()
    }
}

impl Crc32 {
    pub const fn novy() -> Crc32 {
        Crc32(0xFFFF_FFFF)
    }

    pub fn pridaj(&mut self, data: &[u8]) {
        self.0 = pokracuj(self.0, data);
    }

    pub fn hodnota(&self) -> u32 {
        self.0 ^ 0xFFFF_FFFF
    }
}

/// CRC-32 celých údajov.
pub fn crc32(data: &[u8]) -> u32 {
    pokracuj(0xFFFF_FFFF, data) ^ 0xFFFF_FFFF
}

#[cfg(test)]
mod skusky {
    use super::*;

    /// Výpočet po jednom bite priamo z definície – nezávislý rozhodca pre tabuľky.
    fn po_bitoch(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 == 1 { (c >> 1) ^ MNOHOCLEN } else { c >> 1 };
            }
        }
        !c
    }

    #[test]
    fn kontrolna_hodnota_a_vektory() {
        // kontrolná hodnota katalógu CRC (Williams; „CRC-32/ISO-HDLC“): „123456789“ → CBF43926
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
        // kúsok IEND z každého súboru PNG: CRC typu „IEND“ = AE426082
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn rovnako_ako_po_bitoch_aj_po_castiach() {
        let data: Vec<u8> = (0..4099u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        for n in 0..64 {
            assert_eq!(crc32(&data[..n]), po_bitoch(&data[..n]), "dĺžka {n}");
        }
        assert_eq!(crc32(&data), po_bitoch(&data));
        for krok in [1, 3, 7, 8, 9, 64, 1000] {
            let mut c = Crc32::default();
            for k in data.chunks(krok) {
                c.pridaj(k);
            }
            assert_eq!(c.hodnota(), crc32(&data), "po {krok} B");
        }
        // surový tvar: bežný CRC = negácia na začiatku a na konci
        assert_eq!(!pokracuj(!0, &data), crc32(&data));
        assert_eq!(pokracuj(0xF2F5_2010, b""), 0xF2F5_2010);
    }
}
