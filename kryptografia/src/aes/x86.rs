//! AES-NI a PCLMULQDQ (x86-64) – len pre PC a CI (zberač, skúšky); zistené za behu `is_x86_feature_detected!`
//! v [`super::schopnosti`]. Intel: *Advanced Encryption Standard (AES) New Instructions Set* (Gueron, 2010) –
//! AESENC/AESENCLAST, AESDEC/AESDECLAST s kľúčmi „Equivalent Inverse Cipher“ (FIPS 197 5.3.5, AESIMC);
//! *Intel Carry-Less Multiplication Instruction and its Usage for Computing the GCM Mode* (Gueron, Kounavis) –
//! PCLMULQDQ s Karatsubom; redukcia je spoločná so softvérom ([`super::ghash::redukuj`]). H56.
//!
//! Vnútorné funkcie bez ukazovateľov sú v Ruste 1.86+ bezpečné vnútri funkcie s rovnakými `target_feature`;
//! nebezpečné je len volanie takej funkcie – smie byť až po overení procesora. Overenie je v [`Kluce::nove`]:
//! [`Kluce`] a [`Ghash`] inak vzniknúť nemôžu, preto ich metódy sú bezpečné (každé volanie má komentár SAFETY).

#![allow(unsafe_code)]

use super::Cesta;
use super::ghash::redukuj;
use core::arch::x86_64::*;

/// Kľúče kôl pre AES-NI – vznikajú len na procesore s AES-NI a PCLMULQDQ (doklad pre bezpečné volania).
/// Šifrovanie: kľúče FIPS 197 5.2; dešifrovanie: K_nr, AESIMC(K_nr−1) … AESIMC(K_1), K_0 (FIPS 197 5.3.5).
#[derive(Clone)]
pub(super) struct Kluce {
    nr: usize,
    sif: [[u8; 16]; 15],
    desif: [[u8; 16]; 15],
}

impl Kluce {
    /// `None`, ak procesor AES-NI a PCLMULQDQ nemá.
    pub(super) fn nove(kola: &[[u8; 16]; 15], nr: usize) -> Option<Kluce> {
        if super::schopnosti::zistena() != Cesta::X86 {
            return None;
        }
        // SAFETY: procesor má AES-NI (zistené vyššie).
        let desif = unsafe { kluce_desifrovania(kola, nr) };
        Some(Kluce { nr, sif: *kola, desif })
    }

    pub(super) fn zasifruj(&self, bloky: &mut [[u8; 16]]) {
        // SAFETY: Kluce vznikajú len na procesore s AES-NI.
        unsafe { zasifruj(self, bloky) }
    }

    pub(super) fn desifruj(&self, bloky: &mut [[u8; 16]]) {
        // SAFETY: Kluce vznikajú len na procesore s AES-NI.
        unsafe { desifruj(self, bloky) }
    }

    /// GHASH s hodnotou H (doklad o PCLMULQDQ sú tieto kľúče).
    pub(super) fn ghash(&self, h: u128) -> Ghash {
        // SAFETY: Kluce vznikajú len na procesore s PCLMULQDQ.
        Ghash { mocniny: unsafe { mocniny(h) } }
    }
}

/// GHASH cez PCLMULQDQ – vzniká len z [`Kluce`]. H128: mocniny H, H², H³, H⁴ (štyri bloky s jednou redukciou).
#[derive(Clone)]
pub(super) struct Ghash {
    mocniny: [u128; 4],
}

impl Ghash {
    /// Y ← (Y ⊕ Bᵢ) · H pre všetky bloky (posledný doplnený nulami).
    pub(super) fn pridaj(&self, y: &mut u128, data: &[u8]) {
        // SAFETY: Ghash vzniká len z Kluce – procesor má PCLMULQDQ.
        unsafe { ghash(&self.mocniny, y, data) }
    }
}

#[target_feature(enable = "sse2")]
#[inline]
fn do_registra(b: &[u8; 16]) -> __m128i {
    let lo = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let hi = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
    _mm_set_epi64x(hi as i64, lo as i64)
}

#[target_feature(enable = "sse2")]
#[inline]
fn z_registra(x: __m128i) -> [u8; 16] {
    let lo = _mm_cvtsi128_si64(x) as u64;
    let hi = _mm_cvtsi128_si64(_mm_unpackhi_epi64(x, x)) as u64;
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&lo.to_le_bytes());
    b[8..].copy_from_slice(&hi.to_le_bytes());
    b
}

/// Kľúče pre dešifrovanie: K_nr, AESIMC(K_nr−1) … AESIMC(K_1), K_0 (FIPS 197 5.3.5).
#[target_feature(enable = "aes,sse2")]
fn kluce_desifrovania(kola: &[[u8; 16]; 15], nr: usize) -> [[u8; 16]; 15] {
    let mut d = [[0u8; 16]; 15];
    d[0] = kola[nr];
    for i in 1..nr {
        d[i] = z_registra(_mm_aesimc_si128(do_registra(&kola[nr - i])));
    }
    d[nr] = kola[0];
    d
}

/// Zašifruje bloky (po štyroch – nezávislé reťazce, aby sa inštrukcie AESENC prekrývali).
#[target_feature(enable = "aes,sse2")]
fn zasifruj(k: &Kluce, bloky: &mut [[u8; 16]]) {
    let nr = k.nr;
    let mut kl = [_mm_setzero_si128(); 15];
    for (r, b) in kl.iter_mut().zip(&k.sif).take(nr + 1) {
        *r = do_registra(b);
    }
    for kus in bloky.chunks_mut(4) {
        let mut s = [_mm_setzero_si128(); 4];
        for (x, b) in s.iter_mut().zip(kus.iter()) {
            *x = _mm_xor_si128(do_registra(b), kl[0]);
        }
        for kolo in &kl[1..nr] {
            for x in s.iter_mut() {
                *x = _mm_aesenc_si128(*x, *kolo);
            }
        }
        for (x, b) in s.iter().zip(kus.iter_mut()) {
            *b = z_registra(_mm_aesenclast_si128(*x, kl[nr]));
        }
    }
}

/// Dešifruje bloky (AESDEC s kľúčmi [`kluce_desifrovania`]).
#[target_feature(enable = "aes,sse2")]
fn desifruj(k: &Kluce, bloky: &mut [[u8; 16]]) {
    let nr = k.nr;
    let mut kl = [_mm_setzero_si128(); 15];
    for (r, b) in kl.iter_mut().zip(&k.desif).take(nr + 1) {
        *r = do_registra(b);
    }
    for kus in bloky.chunks_mut(4) {
        let mut s = [_mm_setzero_si128(); 4];
        for (x, b) in s.iter_mut().zip(kus.iter()) {
            *x = _mm_xor_si128(do_registra(b), kl[0]);
        }
        for kolo in &kl[1..nr] {
            for x in s.iter_mut() {
                *x = _mm_aesdec_si128(*x, *kolo);
            }
        }
        for (x, b) in s.iter().zip(kus.iter_mut()) {
            *b = z_registra(_mm_aesdeclast_si128(*x, kl[nr]));
        }
    }
}

/// a · b bez prenosu, 64 × 64 → 128 bitov (PCLMULQDQ).
#[target_feature(enable = "pclmulqdq,sse2")]
#[inline]
fn nasob64(a: u64, b: u64) -> u128 {
    let r = _mm_clmulepi64_si128(_mm_cvtsi64_si128(a as i64), _mm_cvtsi64_si128(b as i64), 0x00);
    let lo = _mm_cvtsi128_si64(r) as u64;
    let hi = _mm_cvtsi128_si64(_mm_unpackhi_epi64(r, r)) as u64;
    ((hi as u128) << 64) | lo as u128
}

/// x · y bez prenosu a bez redukcie (Karatsuba): 256 bitov (horná, dolná polovica) vo formáte pre [`redukuj`].
#[target_feature(enable = "pclmulqdq,sse2")]
#[inline]
fn sucin(x: u128, y: u128) -> (u128, u128) {
    let (a, b) = (x as u64, (x >> 64) as u64);
    let (c, d) = (y as u64, (y >> 64) as u64);
    let dole = nasob64(a, c);
    let hore = nasob64(b, d);
    let stred = nasob64(a ^ b, c ^ d) ^ dole ^ hore;
    (hore ^ (stred >> 64), dole ^ (stred << 64))
}

/// H, H², H³, H⁴ v GF(2¹²⁸).
#[target_feature(enable = "pclmulqdq,sse2")]
fn mocniny(h: u128) -> [u128; 4] {
    let mut m = [h; 4];
    for i in 1..4 {
        let (hore, dole) = sucin(m[i - 1], h);
        m[i] = redukuj(hore, dole);
    }
    m
}

/// GHASH (SP 800-38D 6.4). H128: po štyroch blokoch Y ← (Y ⊕ B₁)·H⁴ ⊕ B₂·H³ ⊕ B₃·H² ⊕ B₄·H – súčiny bez redukcie
/// sa sčítajú (XOR) a redukujú raz ([`redukuj`] je lineárna); v poli je to presne štyrikrát Y ← (Y ⊕ Bᵢ)·H
/// (rovnaký výsledok – skúška proti softvéru a vektory NIST). Štyri násobenia od seba nezávisia (prekrytie
/// v potrubí) a ubudnú tri redukcie zo štyroch.
#[target_feature(enable = "pclmulqdq,sse2")]
fn ghash(m: &[u128; 4], y: &mut u128, data: &[u8]) {
    let blok = |k: &[u8]| u128::from_be_bytes(k.try_into().unwrap_or([0; 16]));
    let mut v = *y;
    let mut stvorice = data.chunks_exact(64);
    for s in &mut stvorice {
        let (h0, d0) = sucin(v ^ blok(&s[..16]), m[3]);
        let (h1, d1) = sucin(blok(&s[16..32]), m[2]);
        let (h2, d2) = sucin(blok(&s[32..48]), m[1]);
        let (h3, d3) = sucin(blok(&s[48..]), m[0]);
        v = redukuj(h0 ^ h1 ^ h2 ^ h3, d0 ^ d1 ^ d2 ^ d3);
    }
    let mut kusy = stvorice.remainder().chunks_exact(16);
    for kus in &mut kusy {
        let (hore, dole) = sucin(v ^ blok(kus), m[0]);
        v = redukuj(hore, dole);
    }
    let zvysok = kusy.remainder();
    if !zvysok.is_empty() {
        let mut b = [0u8; 16];
        b[..zvysok.len()].copy_from_slice(zvysok);
        let (hore, dole) = sucin(v ^ u128::from_be_bytes(b), m[0]);
        v = redukuj(hore, dole);
    }
    *y = v;
}

/// Súčin bez prenosu pre skúšky; `None` bez PCLMULQDQ.
#[cfg(test)]
pub(super) fn nasob64_hw(a: u64, b: u64) -> Option<u128> {
    // SAFETY: PCLMULQDQ overené podmienkou.
    (super::schopnosti::zistena() == Cesta::X86).then(|| unsafe { nasob64(a, b) })
}
