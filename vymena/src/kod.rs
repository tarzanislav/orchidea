//! Tajomstvo domácnosti (16 náhodných bajtov) a jeho kód na opísanie: 26 znakov po 5 bitov (na konci dva nulové
//! bity) a dva kontrolné znaky z prvých 10 bitov SHA-256 tajomstva, v siedmich skupinách po štyri. Abeceda je bez
//! I, L, O a U.

use orchidea_kryptografia::Odtlacok;
use orchidea_kryptografia::sha2::Sha256;

const ABECEDA: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const ZNAKOV: usize = 28;

/// Spoločné tajomstvo počítačov jedného človeka.
#[derive(Clone, PartialEq, Eq)]
pub struct Tajomstvo([u8; 16]);

impl std::fmt::Debug for Tajomstvo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tajomstvo(…)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaKodu {
    /// znak, ktorý v kóde nemôže byť
    Znak,
    /// kód nemá 28 znakov
    Dlzka,
    /// kontrolné znaky alebo posledné dva bity nesedia (preklep)
    Kontrola,
}

impl Tajomstvo {
    /// Bajty musia byť zo systémového zdroja náhody (dodá program).
    pub fn nove(nahodne: [u8; 16]) -> Tajomstvo {
        Tajomstvo(nahodne)
    }

    /// Len na úschovu v systéme a na odvodenie kľúčov.
    pub fn bajty(&self) -> &[u8; 16] {
        &self.0
    }

    /// Kód na opísanie: `XXXX-XXXX-XXXX-XXXX-XXXX-XXXX-XXXX`.
    pub fn kod(&self) -> String {
        let cislo = u128::from_be_bytes(self.0);
        let znak = |i: usize| (if i < 25 { cislo >> (123 - 5 * i) } else { cislo << 2 } & 31) as usize;
        let k = kontrola(&self.0);
        let mut t = String::with_capacity(34);
        for (i, h) in (0..26).map(znak).chain([k >> 5, k & 31]).enumerate() {
            if i > 0 && i % 4 == 0 {
                t.push('-');
            }
            t.push(ABECEDA[h] as char);
        }
        t
    }

    /// Prečíta opísaný kód. Odpustí malé písmená, medzery a pomlčky; O berie ako 0, I a L ako 1.
    pub fn z_kodu(t: &str) -> Result<Tajomstvo, ChybaKodu> {
        let mut h = Vec::with_capacity(ZNAKOV);
        for c in t.chars().filter(|c| !c.is_whitespace() && !matches!(c, '-' | '‐' | '‑' | '–' | '—'))
        {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            h.push(ABECEDA.iter().position(|a| *a as char == c).ok_or(ChybaKodu::Znak)?);
        }
        if h.len() != ZNAKOV {
            return Err(ChybaKodu::Dlzka);
        }
        let cislo = h[..25].iter().fold(0u128, |n, x| (n << 5) | *x as u128);
        let bajty = ((cislo << 3) | (h[25] >> 2) as u128).to_be_bytes();
        if h[25] & 3 != 0 || kontrola(&bajty) != (h[26] << 5) | h[27] {
            return Err(ChybaKodu::Kontrola);
        }
        Ok(Tajomstvo(bajty))
    }
}

/// Prvých 10 bitov SHA-256.
fn kontrola(t: &[u8; 16]) -> usize {
    let h = Sha256::z(t);
    (h[0] as usize) << 2 | (h[1] as usize) >> 6
}
