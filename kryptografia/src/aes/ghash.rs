//! GHASH (NIST SP 800-38D 6.4) – násobenie v GF(2¹²⁸) v konštantnom čase bez tabuliek a bez vetvenia (H56).
//!
//! **Násobenie bez prenosu (carry-less) celočíselným násobením s medzerami (vlastné odvodenie):** x a y (32 bitov)
//! sa rozdelia na štyri časti podľa zvyšku polohy bitu mod 4: xᵢ = x & 0x1111_1111 << i. Celočíselný súčin
//! xᵢ · yⱼ má na polohe p (p ≡ i + j mod 4) súčet počtu dvojíc bitov s a + b = p; dvojíc je najviac 8 (xᵢ má
//! 8 bitov), súčet sa teda zmestí do 4 bitov p … p + 3 a prenos nikdy nedosiahne polohu p + 4 tej istej triedy.
//! Najnižší bit súčtu je parita = bit súčinu bez prenosu. Súčiny tej istej triedy sa zlúčia XOR (parita sa sčíta
//! mod 2) a nakoniec sa nechajú len polohy triedy (maska). Násobenie 64-bitových čísel je na doskách ARMv8 (A53,
//! A72) aj x86-64 v konštantnom čase; [H] na ARM11 (ARMv6) môže UMULL skončiť skôr podľa veľkosti operandu.
//!
//! 128 × 128 bitov: dvakrát Karatsuba (1962) – 3 × (64 × 64) a každé 3 × (32 × 32), spolu 9 násobení 32 × 32
//! (144 celočíselných násobení); y = H je pevné, jeho časti sú rozdelené vopred.
//!
//! **Redukcia v bitovo obrátenom poradí GCM (vlastné odvodenie; ten istý postup opisuje S. Gueron, M. Kounavis:
//! *Intel Carry-Less Multiplication Instruction and its Usage for Computing the GCM Mode*, Intel 2010):** blok
//! ako číslo `u128::from_be_bytes` má koeficient x⁰ na najvyššom bite. Súčin týchto čísel bez prenosu W (256
//! bitov) má koeficient x^k na bite 254 − k; po W ≪ 1 je horná polovica U = D mod x¹²⁸ a dolná L = D div x¹²⁸
//! (obe vo formáte GCM). Platí x¹²⁸ ≡ x⁷ + x² + x + 1 a násobenie xᵏ je vo formáte GCM posun doprava o k:
//! L·(1 + x + x² + x⁷) = L ⊕ L≫1 ⊕ L≫2 ⊕ L≫7 a bity, ktoré vypadnú (E = L≪127 ⊕ L≪126 ⊕ L≪121, stupeň ≤ 5),
//! sa zredukujú ešte raz: E ⊕ E≫1 ⊕ E≫2 ⊕ E≫7 (stupeň ≤ 12, nič už nevypadne).

/// 256-bitový súčin (horná, dolná polovica) → prvok GF(2¹²⁸) vo formáte GCM.
#[inline(always)]
pub(super) fn redukuj(hore: u128, dole: u128) -> u128 {
    let u = (hore << 1) | (dole >> 127);
    let l = dole << 1;
    let e = (l << 127) ^ (l << 126) ^ (l << 121);
    u ^ l ^ (l >> 1) ^ (l >> 2) ^ (l >> 7) ^ e ^ (e >> 1) ^ (e >> 2) ^ (e >> 7)
}

const M32: [u64; 4] = [0x1111_1111, 0x2222_2222, 0x4444_4444, 0x8888_8888];
const M64: [u64; 4] =
    [0x1111_1111_1111_1111, 0x2222_2222_2222_2222, 0x4444_4444_4444_4444, 0x8888_8888_8888_8888];

/// Operand y rozdelený na štyri triedy (y & 0x1111_1111 << j).
type Rozdeleny = [u64; 4];

#[inline(always)]
fn rozdel(y: u32) -> Rozdeleny {
    let y = y as u64;
    [y & M32[0], y & M32[1], y & M32[2], y & M32[3]]
}

/// x · y bez prenosu, 32 × 32 → 64 bitov (pozri hlavičku modulu).
#[inline(always)]
fn nasob32(x: u32, y: &Rozdeleny) -> u64 {
    let x = x as u64;
    let (x0, x1, x2, x3) = (x & M32[0], x & M32[1], x & M32[2], x & M32[3]);
    let (y0, y1, y2, y3) = (y[0], y[1], y[2], y[3]);
    // trieda t: súčiny xᵢ·yⱼ s i + j ≡ t (mod 4)
    let z0 = x0.wrapping_mul(y0) ^ x1.wrapping_mul(y3) ^ x2.wrapping_mul(y2) ^ x3.wrapping_mul(y1);
    let z1 = x0.wrapping_mul(y1) ^ x1.wrapping_mul(y0) ^ x2.wrapping_mul(y3) ^ x3.wrapping_mul(y2);
    let z2 = x0.wrapping_mul(y2) ^ x1.wrapping_mul(y1) ^ x2.wrapping_mul(y0) ^ x3.wrapping_mul(y3);
    let z3 = x0.wrapping_mul(y3) ^ x1.wrapping_mul(y2) ^ x2.wrapping_mul(y1) ^ x3.wrapping_mul(y0);
    (z0 & M64[0]) | (z1 & M64[1]) | (z2 & M64[2]) | (z3 & M64[3])
}

/// Operand 64 bitov pre Karatsubu: dolná, horná polovica a ich XOR.
type Karatsuba64 = [Rozdeleny; 3];

#[inline(always)]
fn priprav64(y: u64) -> Karatsuba64 {
    let (a, b) = (y as u32, (y >> 32) as u32);
    [rozdel(a), rozdel(b), rozdel(a ^ b)]
}

/// x · y bez prenosu, 64 × 64 → 128 bitov (Karatsuba).
#[inline(always)]
fn nasob64(x: u64, y: &Karatsuba64) -> u128 {
    let (a, b) = (x as u32, (x >> 32) as u32);
    let dole = nasob32(a, &y[0]);
    let hore = nasob32(b, &y[1]);
    let stred = nasob32(a ^ b, &y[2]) ^ dole ^ hore;
    (dole as u128) ^ ((stred as u128) << 32) ^ ((hore as u128) << 64)
}

/// Softvérové násobenie hodnotou H (pripravené časti H pre Karatsubu na oboch úrovniach).
#[derive(Clone)]
pub(super) struct Soft {
    h: [Karatsuba64; 3],
}

impl Soft {
    pub(super) fn novy(h: u128) -> Soft {
        let (a, b) = (h as u64, (h >> 64) as u64);
        Soft { h: [priprav64(a), priprav64(b), priprav64(a ^ b)] }
    }

    /// x · H v GF(2¹²⁸) (formát GCM).
    #[inline(always)]
    pub(super) fn nasob(&self, x: u128) -> u128 {
        let (a, b) = (x as u64, (x >> 64) as u64);
        let dole = nasob64(a, &self.h[0]);
        let hore = nasob64(b, &self.h[1]);
        let stred = nasob64(a ^ b, &self.h[2]) ^ dole ^ hore;
        redukuj(hore ^ (stred >> 64), dole ^ (stred << 64))
    }

    /// Y ← (Y ⊕ Bᵢ) · H pre všetky bloky údajov (posledný neúplný doplnený nulami, SP 800-38D 6.4 a 7.1).
    pub(super) fn pridaj(&self, y: &mut u128, data: &[u8]) {
        let mut v = *y;
        let mut kusy = data.chunks_exact(16);
        for kus in &mut kusy {
            let b: [u8; 16] = kus.try_into().unwrap_or([0; 16]);
            v = self.nasob(v ^ u128::from_be_bytes(b));
        }
        let zvysok = kusy.remainder();
        if !zvysok.is_empty() {
            let mut b = [0u8; 16];
            b[..zvysok.len()].copy_from_slice(zvysok);
            v = self.nasob(v ^ u128::from_be_bytes(b));
        }
        *y = v;
    }
}

/// Súčin bez prenosu 64 × 64 → 128 bitov softvérom (aj pre skúšky hardvérových ciest).
#[cfg(test)]
pub(super) fn nasob64_soft(x: u64, y: u64) -> u128 {
    nasob64(x, &priprav64(y))
}

#[cfg(test)]
mod testy {
    use super::super::referencia;
    use super::*;

    /// Súčin bez prenosu po bitoch (definícia).
    fn clmul_po_bitoch(x: u64, y: u64) -> u128 {
        (0..64).filter(|i| (y >> i) & 1 == 1).fold(0u128, |z, i| z ^ ((x as u128) << i))
    }

    fn nahodne(stav: &mut u64) -> u64 {
        // xorshift64* (Vigna 2016) – len skúšobné hodnoty
        *stav ^= *stav >> 12;
        *stav ^= *stav << 25;
        *stav ^= *stav >> 27;
        stav.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    #[test]
    fn nasobenie_bez_prenosu() {
        let mut s = 0x1234_5678_9abc_def1u64;
        let mut hodnoty = vec![0, 1, u64::MAX, 0x8000_0000_0000_0000, 0xffff_ffff, 0x1111_1111_1111_1111];
        for _ in 0..2000 {
            hodnoty.push(nahodne(&mut s));
        }
        for (i, &x) in hodnoty.iter().enumerate() {
            let y = hodnoty[(i * 7 + 3) % hodnoty.len()];
            assert_eq!(nasob64_soft(x, y), clmul_po_bitoch(x, y), "{x:#x} · {y:#x}");
            assert_eq!(
                nasob32(x as u32, &rozdel(y as u32)) as u128,
                clmul_po_bitoch(x & 0xffff_ffff, y & 0xffff_ffff)
            );
        }
    }

    #[test]
    fn nasobenie_gf128_ako_referencia() {
        let mut s = 0x0bad_cafe_dead_beefu64;
        let n = |s: &mut u64| ((nahodne(s) as u128) << 64) | nahodne(s) as u128;
        let mut dvojice = vec![(0u128, 0u128), (1 << 127, 1 << 127), (u128::MAX, u128::MAX), (1, 1 << 127)];
        for _ in 0..2000 {
            dvojice.push((n(&mut s), n(&mut s)));
        }
        for (x, h) in dvojice {
            assert_eq!(Soft::novy(h).nasob(x), referencia::gf128_nasob(x, h), "{x:#x} · {h:#x}");
        }
    }
}
