// SPDX-License-Identifier: Apache-2.0
//! Kódy s premenlivou dĺžkou (H.262, príloha B). Zapísané sú ako bity a význam, z nich sa pri prvom použití postavia
//! tabuľky na priame hľadanie. Každý zápis overuje skúška proti nezávislému dekodéru (`nastroje/mpeg2_rozhodca.py`).

use crate::bity::Bity;
use std::sync::LazyLock;

/// Kód v tabuľke: dĺžka 0 = taký kód nie je.
#[derive(Debug, Clone, Copy, Default)]
struct Zapis {
    dlzka: u8,
    hodnota: u8,
}

/// Tabuľka priamo podľa najbližších `bitov`.
#[derive(Debug)]
pub struct Kody {
    bitov: u32,
    v: Vec<Zapis>,
}

fn bity_zapisu(kod: &str) -> (u32, u32) {
    kod.bytes().fold((0, 0), |(k, n), b| (k << 1 | u32::from(b == b'1'), n + 1))
}

impl Kody {
    pub fn nove(bitov: u32, kody: &[(&str, u8)]) -> Self {
        let mut v = vec![Zapis::default(); 1 << bitov];
        for &(kod, hodnota) in kody {
            let (k, n) = bity_zapisu(kod);
            let od = (k << (bitov - n)) as usize;
            v[od..od + (1 << (bitov - n))].fill(Zapis { dlzka: n as u8, hodnota });
        }
        Self { bitov, v }
    }

    #[inline]
    pub fn citaj(&self, b: &mut Bity) -> Option<u8> {
        let z = self.v[b.pozri(self.bitov) as usize];
        b.posun(z.dlzka.into());
        (z.dlzka > 0).then_some(z.hodnota)
    }
}

/// Prírastok adresy makrobloku (B.1).
pub const PRESKOK: u8 = 34;
pub const VYPLN: u8 = 35;
pub const ADRESA: [(&str, u8); 35] = [
    ("1", 1),
    ("011", 2),
    ("010", 3),
    ("0011", 4),
    ("0010", 5),
    ("00011", 6),
    ("00010", 7),
    ("0000111", 8),
    ("0000110", 9),
    ("00001011", 10),
    ("00001010", 11),
    ("00001001", 12),
    ("00001000", 13),
    ("00000111", 14),
    ("00000110", 15),
    ("0000010111", 16),
    ("0000010110", 17),
    ("0000010101", 18),
    ("0000010100", 19),
    ("0000010011", 20),
    ("0000010010", 21),
    ("00000100011", 22),
    ("00000100010", 23),
    ("00000100001", 24),
    ("00000100000", 25),
    ("00000011111", 26),
    ("00000011110", 27),
    ("00000011101", 28),
    ("00000011100", 29),
    ("00000011011", 30),
    ("00000011010", 31),
    ("00000011001", 32),
    ("00000011000", 33),
    ("00000001000", PRESKOK),
    ("00000001111", VYPLN),
];

/// Druh makrobloku (B.2 až B.4) ako súčet príznakov.
pub const KVANT: u8 = 1;
pub const VPRED: u8 = 2;
pub const VZAD: u8 = 4;
pub const KOEFICIENTY: u8 = 8;
pub const INTRA: u8 = 16;
pub const DRUH_I: [(&str, u8); 2] = [("1", INTRA), ("01", INTRA | KVANT)];
pub const DRUH_P: [(&str, u8); 7] = [
    ("1", VPRED | KOEFICIENTY),
    ("01", KOEFICIENTY),
    ("001", VPRED),
    ("00011", INTRA),
    ("00010", VPRED | KOEFICIENTY | KVANT),
    ("00001", KOEFICIENTY | KVANT),
    ("000001", INTRA | KVANT),
];
pub const DRUH_B: [(&str, u8); 11] = [
    ("10", VPRED | VZAD),
    ("11", VPRED | VZAD | KOEFICIENTY),
    ("010", VZAD),
    ("011", VZAD | KOEFICIENTY),
    ("0010", VPRED),
    ("0011", VPRED | KOEFICIENTY),
    ("00011", INTRA),
    ("00010", VPRED | VZAD | KOEFICIENTY | KVANT),
    ("000011", VPRED | KOEFICIENTY | KVANT),
    ("000010", VZAD | KOEFICIENTY | KVANT),
    ("000001", INTRA | KVANT),
];

/// Ktoré bloky majú koeficienty (B.9); bit 5 je prvý blok jasu, bit 0 druhá farba.
pub const BLOKY: [(&str, u8); 64] = [
    ("111", 60),
    ("1101", 4),
    ("1100", 8),
    ("1011", 16),
    ("1010", 32),
    ("10011", 12),
    ("10010", 48),
    ("10001", 20),
    ("10000", 40),
    ("01111", 28),
    ("01110", 44),
    ("01101", 52),
    ("01100", 56),
    ("01011", 1),
    ("01010", 61),
    ("01001", 2),
    ("01000", 62),
    ("001111", 24),
    ("001110", 36),
    ("001101", 3),
    ("001100", 63),
    ("0010111", 5),
    ("0010110", 9),
    ("0010101", 17),
    ("0010100", 33),
    ("0010011", 6),
    ("0010010", 10),
    ("0010001", 18),
    ("0010000", 34),
    ("00011111", 7),
    ("00011110", 11),
    ("00011101", 19),
    ("00011100", 35),
    ("00011011", 13),
    ("00011010", 49),
    ("00011001", 21),
    ("00011000", 41),
    ("00010111", 14),
    ("00010110", 50),
    ("00010101", 22),
    ("00010100", 42),
    ("00010011", 15),
    ("00010010", 51),
    ("00010001", 23),
    ("00010000", 43),
    ("00001111", 25),
    ("00001110", 37),
    ("00001101", 26),
    ("00001100", 38),
    ("00001011", 29),
    ("00001010", 45),
    ("00001001", 53),
    ("00001000", 57),
    ("00000111", 30),
    ("00000110", 46),
    ("00000101", 54),
    ("00000100", 58),
    ("000000111", 31),
    ("000000110", 47),
    ("000000101", 55),
    ("000000100", 59),
    ("000000011", 27),
    ("000000010", 39),
    ("000000001", 0),
];

/// Veľkosť zmeny vektora (B.10) bez znamienka.
pub const VEKTOR: [(&str, u8); 17] = [
    ("1", 0),
    ("01", 1),
    ("001", 2),
    ("0001", 3),
    ("000011", 4),
    ("0000101", 5),
    ("0000100", 6),
    ("0000011", 7),
    ("000001011", 8),
    ("000001010", 9),
    ("000001001", 10),
    ("0000010001", 11),
    ("0000010000", 12),
    ("0000001111", 13),
    ("0000001110", 14),
    ("0000001101", 15),
    ("0000001100", 16),
];

/// Počet bitov jednosmernej zložky (B.12 jas, B.13 farba).
pub const JAS: [(&str, u8); 12] = [
    ("100", 0),
    ("00", 1),
    ("01", 2),
    ("101", 3),
    ("110", 4),
    ("1110", 5),
    ("11110", 6),
    ("111110", 7),
    ("1111110", 8),
    ("11111110", 9),
    ("111111110", 10),
    ("111111111", 11),
];
pub const FARBA: [(&str, u8); 12] = [
    ("00", 0),
    ("01", 1),
    ("10", 2),
    ("110", 3),
    ("1110", 4),
    ("11110", 5),
    ("111110", 6),
    ("1111110", 7),
    ("11111110", 8),
    ("111111110", 9),
    ("1111111110", 10),
    ("1111111111", 11),
];

/// Koeficienty: (kód bez znamienka, počet núl, veľkosť).
pub type Koeficient = (&'static str, u8, u8);

/// Len v tabuľke 0 (B.14); prvý koeficient bloku mimo intra má pre (0, 1) kód `1`.
pub const NULA: [Koeficient; 42] = [
    ("11", 0, 1),
    ("011", 1, 1),
    ("0100", 0, 2),
    ("0101", 2, 1),
    ("00101", 0, 3),
    ("00111", 3, 1),
    ("00110", 4, 1),
    ("000110", 1, 2),
    ("000111", 5, 1),
    ("000101", 6, 1),
    ("000100", 7, 1),
    ("0000110", 0, 4),
    ("0000100", 2, 2),
    ("0000111", 8, 1),
    ("0000101", 9, 1),
    ("00100110", 0, 5),
    ("00100001", 0, 6),
    ("00100101", 1, 3),
    ("00100100", 3, 2),
    ("00100111", 10, 1),
    ("00100011", 11, 1),
    ("00100010", 12, 1),
    ("00100000", 13, 1),
    ("0000001010", 0, 7),
    ("0000001100", 1, 4),
    ("0000001011", 2, 3),
    ("0000001111", 4, 2),
    ("0000001001", 5, 2),
    ("0000001110", 14, 1),
    ("0000001101", 15, 1),
    ("0000001000", 16, 1),
    ("000000011101", 0, 8),
    ("000000011000", 0, 9),
    ("000000010011", 0, 10),
    ("000000010000", 0, 11),
    ("000000011011", 1, 5),
    ("000000010100", 2, 4),
    ("0000000011010", 0, 12),
    ("0000000011001", 0, 13),
    ("0000000011000", 0, 14),
    ("0000000010111", 0, 15),
    ("000000011100", 3, 3),
];
pub const KONIEC_NULA: &str = "10";

/// Len v tabuľke 1 (B.15).
pub const JEDEN: [Koeficient; 42] = [
    ("10", 0, 1),
    ("010", 1, 1),
    ("110", 0, 2),
    ("00101", 2, 1),
    ("0111", 0, 3),
    ("00111", 3, 1),
    ("000110", 4, 1),
    ("00110", 1, 2),
    ("000111", 5, 1),
    ("0000110", 6, 1),
    ("0000100", 7, 1),
    ("11100", 0, 4),
    ("0000111", 2, 2),
    ("0000101", 8, 1),
    ("1111000", 9, 1),
    ("11101", 0, 5),
    ("000101", 0, 6),
    ("1111001", 1, 3),
    ("00100110", 3, 2),
    ("1111010", 10, 1),
    ("00100001", 11, 1),
    ("00100101", 12, 1),
    ("00100100", 13, 1),
    ("000100", 0, 7),
    ("00100111", 1, 4),
    ("11111100", 2, 3),
    ("11111101", 4, 2),
    ("000000100", 5, 2),
    ("000000101", 14, 1),
    ("000000111", 15, 1),
    ("0000001101", 16, 1),
    ("1111011", 0, 8),
    ("1111100", 0, 9),
    ("00100011", 0, 10),
    ("00100010", 0, 11),
    ("00100000", 1, 5),
    ("0000001100", 2, 4),
    ("11111010", 0, 12),
    ("11111011", 0, 13),
    ("11111110", 0, 14),
    ("11111111", 0, 15),
    ("000000011100", 3, 3),
];
pub const KONIEC_JEDEN: &str = "0110";

/// Dlhé kódy majú obe tabuľky rovnaké.
pub const SPOLOCNE: [Koeficient; 69] = [
    ("000000010010", 4, 3),
    ("000000011110", 6, 2),
    ("000000010101", 7, 2),
    ("000000010001", 8, 2),
    ("000000011111", 17, 1),
    ("000000011010", 18, 1),
    ("000000011001", 19, 1),
    ("000000010111", 20, 1),
    ("000000010110", 21, 1),
    ("0000000010110", 1, 6),
    ("0000000010101", 1, 7),
    ("0000000010100", 2, 5),
    ("0000000010011", 3, 4),
    ("0000000010010", 5, 3),
    ("0000000010001", 9, 2),
    ("0000000010000", 10, 2),
    ("0000000011111", 22, 1),
    ("0000000011110", 23, 1),
    ("0000000011101", 24, 1),
    ("0000000011100", 25, 1),
    ("0000000011011", 26, 1),
    ("00000000011111", 0, 16),
    ("00000000011110", 0, 17),
    ("00000000011101", 0, 18),
    ("00000000011100", 0, 19),
    ("00000000011011", 0, 20),
    ("00000000011010", 0, 21),
    ("00000000011001", 0, 22),
    ("00000000011000", 0, 23),
    ("00000000010111", 0, 24),
    ("00000000010110", 0, 25),
    ("00000000010101", 0, 26),
    ("00000000010100", 0, 27),
    ("00000000010011", 0, 28),
    ("00000000010010", 0, 29),
    ("00000000010001", 0, 30),
    ("00000000010000", 0, 31),
    ("000000000011000", 0, 32),
    ("000000000010111", 0, 33),
    ("000000000010110", 0, 34),
    ("000000000010101", 0, 35),
    ("000000000010100", 0, 36),
    ("000000000010011", 0, 37),
    ("000000000010010", 0, 38),
    ("000000000010001", 0, 39),
    ("000000000010000", 0, 40),
    ("000000000011111", 1, 8),
    ("000000000011110", 1, 9),
    ("000000000011101", 1, 10),
    ("000000000011100", 1, 11),
    ("000000000011011", 1, 12),
    ("000000000011010", 1, 13),
    ("000000000011001", 1, 14),
    ("0000000000010011", 1, 15),
    ("0000000000010010", 1, 16),
    ("0000000000010001", 1, 17),
    ("0000000000010000", 1, 18),
    ("0000000000010100", 6, 3),
    ("0000000000011010", 11, 2),
    ("0000000000011001", 12, 2),
    ("0000000000011000", 13, 2),
    ("0000000000010111", 14, 2),
    ("0000000000010110", 15, 2),
    ("0000000000010101", 16, 2),
    ("0000000000011111", 27, 1),
    ("0000000000011110", 28, 1),
    ("0000000000011101", 29, 1),
    ("0000000000011100", 30, 1),
    ("0000000000011011", 31, 1),
];
pub const UNIK: &str = "000001";

/// Čo znamená kód koeficientu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Krok {
    /// dĺžka kódu bez znamienka; 0 = neplatný
    pub dlzka: u8,
    pub nul: u8,
    /// 0 = zvláštny kód: `nul` je [`KONIEC`] alebo [`INAK`]
    pub velkost: u8,
}

pub const KONIEC: u8 = 1;
pub const INAK: u8 = 2;

/// Kódy do 10 bitov sú v prvej tabuľke, dlhšie začínajú siedmimi nulami a sú v druhej.
pub struct Koeficienty {
    kratke: [Krok; 1 << 10],
    dlhe: [Krok; 1 << 9],
}

impl Koeficienty {
    fn nove(vlastne: &[Koeficient], koniec: &str) -> Self {
        let mut t = Self { kratke: [Krok::default(); 1 << 10], dlhe: [Krok::default(); 1 << 9] };
        let zvlastne = [(koniec, KONIEC, 0), (UNIK, INAK, 0)];
        for &(kod, nul, velkost) in vlastne.iter().chain(&SPOLOCNE).chain(&zvlastne) {
            let (k, n) = bity_zapisu(kod);
            let (tab, bitov) = if n <= 10 { (&mut t.kratke[..], 10) } else { (&mut t.dlhe[..], 16) };
            let od = (k << (bitov - n)) as usize;
            tab[od..od + (1 << (bitov - n))].fill(Krok { dlzka: n as u8, nul, velkost });
        }
        t
    }

    /// Podľa najbližších 16 bitov.
    #[inline(always)]
    pub fn najdi(&self, bity: u32) -> Krok {
        if bity >= 1 << 9 {
            self.kratke[(bity >> 6 & 1023) as usize]
        } else {
            self.dlhe[(bity & 511) as usize]
        }
    }
}

pub struct Tabulky {
    pub adresa: Kody,
    pub druh: [Kody; 3],
    pub bloky: Kody,
    pub vektor: Kody,
    pub velkost: [Kody; 2],
    pub koeficienty: [Koeficienty; 2],
}

pub static TABULKY: LazyLock<Tabulky> = LazyLock::new(|| Tabulky {
    adresa: Kody::nove(11, &ADRESA),
    druh: [Kody::nove(2, &DRUH_I), Kody::nove(6, &DRUH_P), Kody::nove(6, &DRUH_B)],
    bloky: Kody::nove(9, &BLOKY),
    vektor: Kody::nove(10, &VEKTOR),
    velkost: [Kody::nove(9, &JAS), Kody::nove(10, &FARBA)],
    koeficienty: [Koeficienty::nove(&NULA, KONIEC_NULA), Koeficienty::nove(&JEDEN, KONIEC_JEDEN)],
});

/// Poradie koeficientov: miesto v bloku po riadkoch.
pub const CIKCAK: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7,
    14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39,
    46, 53, 60, 61, 54, 47, 55, 62, 63,
];
pub const PRE_POLIA: [u8; 64] = [
    0, 8, 16, 24, 1, 9, 2, 10, 17, 25, 32, 40, 48, 56, 57, 49, 41, 33, 26, 18, 3, 11, 4, 12, 19, 27, 34, 42,
    50, 58, 35, 43, 51, 59, 20, 28, 5, 13, 6, 14, 21, 29, 36, 44, 52, 60, 37, 45, 53, 61, 22, 30, 7, 15, 23,
    31, 38, 46, 54, 62, 39, 47, 55, 63,
];

/// Predvolená matica kvantovania intra blokov, po riadkoch; ostatné bloky majú všade 16.
pub const MATICA_INTRA: [u8; 64] = [
    8, 16, 19, 22, 26, 27, 29, 34, 16, 16, 22, 24, 27, 29, 34, 37, 19, 22, 26, 27, 29, 34, 34, 38, 22, 22,
    26, 27, 29, 34, 37, 40, 22, 26, 27, 29, 32, 35, 40, 48, 26, 27, 29, 32, 35, 40, 48, 58, 26, 27, 29, 34,
    38, 46, 56, 69, 27, 29, 35, 38, 46, 56, 69, 83,
];

/// Krok kvantovania pri `q_scale_type` = 1.
pub const NELINEARNE: [u8; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64, 72, 80,
    88, 96, 104, 112,
];

#[cfg(test)]
mod skusky {
    use super::*;
    use std::collections::HashSet;

    /// Žiadny kód nie je začiatkom iného. Vráti, koľko z 2^16 možností kódy zaberú.
    fn jednoznacne(kody: &[&str]) -> u32 {
        for (i, a) in kody.iter().enumerate() {
            for b in &kody[i + 1..] {
                assert!(!a.starts_with(b) && !b.starts_with(a), "{a} a {b}");
            }
        }
        kody.iter().map(|k| 1 << (16 - k.len())).sum()
    }

    #[test]
    fn kody_su_jednoznacne() {
        fn zaberu(t: &[(&str, u8)]) -> u32 {
            assert_eq!(t.iter().map(|x| x.1).collect::<HashSet<_>>().len(), t.len(), "každý význam raz");
            jednoznacne(&t.iter().map(|x| x.0).collect::<Vec<_>>())
        }
        let cele = 1 << 16;
        assert_eq!([zaberu(&JAS), zaberu(&FARBA)], [cele; 2]);
        assert_eq!(zaberu(&BLOKY), cele - (1 << 7), "voľný je len kód zo samých núl");
        // voľné sú len kódy, ktoré by sa mohli pomýliť so značkou začiatku
        assert_eq!([zaberu(&DRUH_P), zaberu(&DRUH_B)], [cele - (1 << 10); 2]);
        assert_eq!(zaberu(&VEKTOR), cele - 12 * (1 << 6));
        assert_eq!(zaberu(&ADRESA), (2_048 - 24 + 2) * 32);
    }

    #[test]
    fn koeficienty_su_jednoznacne() {
        for (vlastne, koniec, volne) in [(NULA, KONIEC_NULA, 16), (JEDEN, KONIEC_JEDEN, 16 + 6 * 16 + 4 * 8)]
        {
            let vsetky: Vec<_> = vlastne.iter().chain(&SPOLOCNE).collect();
            let vyznamy: HashSet<_> = vsetky.iter().map(|k| (k.1, k.2)).collect();
            assert_eq!(vyznamy.len(), 111);
            let mut kody: Vec<&str> = vsetky.iter().map(|k| k.0).collect();
            kody.extend([koniec, UNIK]);
            assert_eq!(jednoznacne(&kody), (1 << 16) - volne);
            let t = Koeficienty::nove(&vlastne, koniec);
            for &&(kod, nul, velkost) in &vsetky {
                let (k, n) = bity_zapisu(kod);
                let ma = Krok { dlzka: n as u8, nul, velkost };
                assert_eq!([t.najdi(k << (16 - n)), t.najdi(((k + 1) << (16 - n)) - 1)], [ma; 2], "{kod}");
            }
        }
    }

    #[test]
    fn poradia_su_uplne() {
        for t in [CIKCAK, PRE_POLIA] {
            assert_eq!(t.iter().collect::<HashSet<_>>().len(), 64);
        }
    }
}
