//! Inštrukcie ARMv8 Cryptographic Extension (aarch64) – AESE/AESMC, AESD/AESIMC a PMULL (H56). Použijú sa len vtedy,
//! keď jadro hlási `HWCAP_AES` aj `HWCAP_PMULL` ([`super::schopnosti`]); dosky bez nich (RPi 3 BCM2837, RPi 4/400
//! BCM2711) idú softvérom.
//!
//! **Zdroje:** Arm Architecture Reference Manual for A-profile (DDI 0487), C7.2 – AESE (AddRoundKey, ShiftRows,
//! SubBytes), AESMC (MixColumns), AESD (AddRoundKey, InvShiftRows, InvSubBytes), AESIMC (InvMixColumns), PMULL
//! (polynomické násobenie 64 × 64 → 128). Kolo FIPS 197 je teda AESMC(AESE(s, Kᵢ)); posledné AESE(s, K_nr−1) ⊕ K_nr.
//! Dešifrovanie podľa FIPS 197 5.3.5 (Equivalent Inverse Cipher): AESD s K_nr, AESIMC(K_nr−1) … AESIMC(K_1),
//! medzi nimi AESIMC, nakoniec ⊕ K_0. GHASH: PMULL s Karatsubom a spoločná redukcia ([`super::ghash::redukuj`]).
//!
//! Vnútorné funkcie `core::arch::aarch64` sú súčasťou štandardnej knižnice Rustu. Podľa verzie Rustu sú tie bez
//! ukazovateľov bezpečné alebo nie – bloky `unsafe` preto majú `allow(unused_unsafe)`. Overenie procesora je
//! v [`Kluce::nove`]: [`Kluce`] a [`Ghash`] inak vzniknúť nemôžu, preto ich metódy sú bezpečné.

#![allow(unsafe_code)]

use super::Cesta;
use super::ghash::redukuj;
use core::arch::aarch64::*;

/// Kľúče kôl pre ARMv8 AES – vznikajú len na procesore s AES a PMULL (doklad pre bezpečné volania).
/// Šifrovanie: kľúče FIPS 197 5.2; dešifrovanie: K_nr, AESIMC(K_nr−1) … AESIMC(K_1), K_0 (FIPS 197 5.3.5).
#[derive(Clone)]
pub(super) struct Kluce {
    nr: usize,
    sif: [[u8; 16]; 15],
    desif: [[u8; 16]; 15],
}

impl Kluce {
    /// `None`, ak jadro AES a PMULL nehlási.
    pub(super) fn nove(kola: &[[u8; 16]; 15], nr: usize) -> Option<Kluce> {
        if super::schopnosti::zistena() != Cesta::Arm {
            return None;
        }
        // SAFETY: procesor má AES (zistené vyššie).
        let desif = unsafe { kluce_desifrovania(kola, nr) };
        Some(Kluce { nr, sif: *kola, desif })
    }

    pub(super) fn zasifruj(&self, bloky: &mut [[u8; 16]]) {
        // SAFETY: Kluce vznikajú len na procesore s AES.
        unsafe { zasifruj(self, bloky) }
    }

    pub(super) fn desifruj(&self, bloky: &mut [[u8; 16]]) {
        // SAFETY: Kluce vznikajú len na procesore s AES.
        unsafe { desifruj(self, bloky) }
    }

    /// GHASH s hodnotou H (doklad o PMULL sú tieto kľúče).
    pub(super) fn ghash(&self, h: u128) -> Ghash {
        Ghash { h }
    }
}

/// GHASH cez PMULL – vzniká len z [`Kluce`].
#[derive(Clone)]
pub(super) struct Ghash {
    h: u128,
}

impl Ghash {
    /// Y ← (Y ⊕ Bᵢ) · H pre všetky bloky (posledný doplnený nulami).
    pub(super) fn pridaj(&self, y: &mut u128, data: &[u8]) {
        // SAFETY: Ghash vzniká len z Kluce – procesor má PMULL.
        unsafe { ghash(self.h, y, data) }
    }
}

/// Kľúče pre dešifrovanie: K_nr, AESIMC(K_nr−1) … AESIMC(K_1), K_0.
#[target_feature(enable = "neon,aes")]
#[allow(unused_unsafe)]
unsafe fn kluce_desifrovania(kola: &[[u8; 16]; 15], nr: usize) -> [[u8; 16]; 15] {
    let mut d = [[0u8; 16]; 15];
    d[0] = kola[nr];
    for i in 1..nr {
        // SAFETY: procesor má AES (overil volajúci); ukazovatele na polia s 16 B.
        unsafe {
            let x = vaesimcq_u8(vld1q_u8(kola[nr - i].as_ptr()));
            vst1q_u8(d[i].as_mut_ptr(), x);
        }
    }
    d[nr] = kola[0];
    d
}

/// Zašifruje bloky (po štyroch – nezávislé reťazce, aby sa AESE/AESMC prekrývali v potrubí).
#[target_feature(enable = "neon,aes")]
#[allow(unused_unsafe)]
unsafe fn zasifruj(k: &Kluce, bloky: &mut [[u8; 16]]) {
    let nr = k.nr;
    // SAFETY: procesor má AES (overil volajúci); každé načítanie a zápis je celé pole [u8; 16].
    unsafe {
        let mut kl = [vdupq_n_u8(0); 15];
        for (r, b) in kl.iter_mut().zip(&k.sif).take(nr + 1) {
            *r = vld1q_u8(b.as_ptr());
        }
        for kus in bloky.chunks_mut(4) {
            let mut s = [vdupq_n_u8(0); 4];
            for (x, b) in s.iter_mut().zip(kus.iter()) {
                *x = vld1q_u8(b.as_ptr());
            }
            for kolo in &kl[..nr - 1] {
                for x in s.iter_mut() {
                    *x = vaesmcq_u8(vaeseq_u8(*x, *kolo));
                }
            }
            for (x, b) in s.iter().zip(kus.iter_mut()) {
                let y = veorq_u8(vaeseq_u8(*x, kl[nr - 1]), kl[nr]);
                vst1q_u8(b.as_mut_ptr(), y);
            }
        }
    }
}

/// Dešifruje bloky (AESD/AESIMC s kľúčmi [`kluce_desifrovania`]).
#[target_feature(enable = "neon,aes")]
#[allow(unused_unsafe)]
unsafe fn desifruj(k: &Kluce, bloky: &mut [[u8; 16]]) {
    let nr = k.nr;
    // SAFETY: ako pri `zasifruj`.
    unsafe {
        let mut kl = [vdupq_n_u8(0); 15];
        for (r, b) in kl.iter_mut().zip(&k.desif).take(nr + 1) {
            *r = vld1q_u8(b.as_ptr());
        }
        for kus in bloky.chunks_mut(4) {
            let mut s = [vdupq_n_u8(0); 4];
            for (x, b) in s.iter_mut().zip(kus.iter()) {
                *x = vaesdq_u8(vld1q_u8(b.as_ptr()), kl[0]);
            }
            for kolo in &kl[1..nr] {
                for x in s.iter_mut() {
                    *x = vaesdq_u8(vaesimcq_u8(*x), *kolo);
                }
            }
            for (x, b) in s.iter().zip(kus.iter_mut()) {
                vst1q_u8(b.as_mut_ptr(), veorq_u8(*x, kl[nr]));
            }
        }
    }
}

/// a · b bez prenosu, 64 × 64 → 128 bitov (PMULL).
#[target_feature(enable = "neon,aes")]
#[inline]
#[allow(unused_unsafe)]
unsafe fn nasob64(a: u64, b: u64) -> u128 {
    // SAFETY: procesor má PMULL (overil volajúci).
    unsafe { vmull_p64(a, b) }
}

#[target_feature(enable = "neon,aes")]
#[inline]
#[allow(unused_unsafe)]
unsafe fn nasob(x: u128, h0: u64, h1: u64) -> u128 {
    let (a, b) = (x as u64, (x >> 64) as u64);
    // SAFETY: procesor má PMULL (overil volajúci).
    let (dole, hore, stred) = unsafe { (nasob64(a, h0), nasob64(b, h1), nasob64(a ^ b, h0 ^ h1)) };
    let stred = stred ^ dole ^ hore;
    redukuj(hore ^ (stred >> 64), dole ^ (stred << 64))
}

#[target_feature(enable = "neon,aes")]
#[allow(unused_unsafe)]
unsafe fn ghash(h: u128, y: &mut u128, data: &[u8]) {
    let (h0, h1) = (h as u64, (h >> 64) as u64);
    let mut v = *y;
    let mut kusy = data.chunks_exact(16);
    for kus in &mut kusy {
        let b: [u8; 16] = kus.try_into().unwrap_or([0; 16]);
        // SAFETY: procesor má PMULL (overil volajúci).
        v = unsafe { nasob(v ^ u128::from_be_bytes(b), h0, h1) };
    }
    let zvysok = kusy.remainder();
    if !zvysok.is_empty() {
        let mut b = [0u8; 16];
        b[..zvysok.len()].copy_from_slice(zvysok);
        // SAFETY: ako vyššie.
        v = unsafe { nasob(v ^ u128::from_be_bytes(b), h0, h1) };
    }
    *y = v;
}

/// Súčin bez prenosu pre skúšky; `None` bez PMULL.
#[cfg(test)]
pub(super) fn nasob64_hw(a: u64, b: u64) -> Option<u128> {
    // SAFETY: PMULL overené podmienkou.
    (super::schopnosti::zistena() == Cesta::Arm).then(|| unsafe { nasob64(a, b) })
}
