//! Pôvodná pomalá implementácia AES a GHASH (do H56) – už len ako nezávislá referencia v skúškach: S-box
//! umocnením x²⁵⁴ v GF(2⁸) po bajtoch (FIPS 197 5.1.1), GHASH po bitoch (NIST SP 800-38D 6.3, algoritmus 1).

/// Násobenie v GF(2⁸) s polynómom x⁸ + x⁴ + x³ + x + 1 (FIPS 197 4.2) – bez vetvenia.
pub(super) fn gf_nasob(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0u8;
    for _ in 0..8 {
        r ^= a & 0u8.wrapping_sub(b & 1);
        let hore = 0u8.wrapping_sub(a >> 7);
        a = (a << 1) ^ (0x1b & hore);
        b >>= 1;
    }
    r
}

fn inverzia(x: u8) -> u8 {
    // x^254 = x^(2+4+8+16+32+64+128)
    let x2 = gf_nasob(x, x);
    let x3 = gf_nasob(x2, x);
    let x6 = gf_nasob(x3, x3);
    let x12 = gf_nasob(x6, x6);
    let x15 = gf_nasob(x12, x3);
    let x30 = gf_nasob(x15, x15);
    let x60 = gf_nasob(x30, x30);
    let x120 = gf_nasob(x60, x60);
    let x126 = gf_nasob(x120, x6);
    let x127 = gf_nasob(x126, x);
    gf_nasob(x127, x127)
}

/// Substitučný box: x⁻¹ (x²⁵⁴) a afinná transformácia s konštantou 0x63 (FIPS 197 5.1.1).
pub(super) fn sbox(x: u8) -> u8 {
    let inv = inverzia(x);
    inv ^ inv.rotate_left(1) ^ inv.rotate_left(2) ^ inv.rotate_left(3) ^ inv.rotate_left(4) ^ 0x63
}

/// Inverzný substitučný box (FIPS 197 5.3.2): inverzná afinná transformácia, potom x⁻¹.
pub(super) fn inv_sbox(y: u8) -> u8 {
    inverzia(y.rotate_left(1) ^ y.rotate_left(3) ^ y.rotate_left(6) ^ 0x05)
}

/// Rozvrh kľúčov (FIPS 197 5.2) po bajtoch.
pub(super) fn kola(kluc: &[u8]) -> Vec<[u8; 16]> {
    let nk = kluc.len() / 4;
    let nr = nk + 6;
    let mut w: Vec<[u8; 4]> = kluc.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    let mut rcon = 1u8;
    for i in nk..4 * (nr + 1) {
        let mut t = w[i - 1];
        if i % nk == 0 {
            t = [sbox(t[1]) ^ rcon, sbox(t[2]), sbox(t[3]), sbox(t[0])];
            rcon = gf_nasob(rcon, 2);
        } else if nk > 6 && i % nk == 4 {
            t = [sbox(t[0]), sbox(t[1]), sbox(t[2]), sbox(t[3])];
        }
        let p = w[i - nk];
        w.push([p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]]);
    }
    w.chunks_exact(4)
        .map(|c| {
            let mut k = [0u8; 16];
            for (j, s) in c.iter().enumerate() {
                k[4 * j..4 * j + 4].copy_from_slice(s);
            }
            k
        })
        .collect()
}

/// Zašifruje jeden blok (FIPS 197 5.1) po bajtoch.
pub(super) fn blok(kola: &[[u8; 16]], b: &mut [u8; 16]) {
    let nr = kola.len() - 1;
    for (x, k) in b.iter_mut().zip(&kola[0]) {
        *x ^= k;
    }
    for (kolo, kluc) in kola.iter().enumerate().skip(1) {
        for x in b.iter_mut() {
            *x = sbox(*x);
        }
        let s = *b;
        for c in 0..4 {
            for r in 0..4 {
                b[4 * c + r] = s[4 * ((c + r) % 4) + r];
            }
        }
        if kolo != nr {
            for c in 0..4 {
                let a = [b[4 * c], b[4 * c + 1], b[4 * c + 2], b[4 * c + 3]];
                let d = |x: u8| gf_nasob(x, 2);
                b[4 * c] = d(a[0]) ^ d(a[1]) ^ a[1] ^ a[2] ^ a[3];
                b[4 * c + 1] = a[0] ^ d(a[1]) ^ d(a[2]) ^ a[2] ^ a[3];
                b[4 * c + 2] = a[0] ^ a[1] ^ d(a[2]) ^ d(a[3]) ^ a[3];
                b[4 * c + 3] = d(a[0]) ^ a[0] ^ a[1] ^ a[2] ^ d(a[3]);
            }
        }
        for (x, k) in b.iter_mut().zip(kluc) {
            *x ^= k;
        }
    }
}

/// Dešifruje jeden blok (FIPS 197 5.3, InvCipher) po bajtoch.
pub(super) fn desifruj_blok(kola: &[[u8; 16]], b: &mut [u8; 16]) {
    let nr = kola.len() - 1;
    for (x, k) in b.iter_mut().zip(&kola[nr]) {
        *x ^= k;
    }
    for kolo in (0..nr).rev() {
        let s = *b;
        for c in 0..4 {
            for r in 0..4 {
                b[4 * c + r] = s[4 * ((c + 4 - r) % 4) + r];
            }
        }
        for x in b.iter_mut() {
            *x = inv_sbox(*x);
        }
        for (x, k) in b.iter_mut().zip(&kola[kolo]) {
            *x ^= k;
        }
        if kolo != 0 {
            for c in 0..4 {
                let a = [b[4 * c], b[4 * c + 1], b[4 * c + 2], b[4 * c + 3]];
                let m = |x: u8, k: u8| gf_nasob(x, k);
                for r in 0..4 {
                    b[4 * c + r] = m(a[r], 0x0e)
                        ^ m(a[(r + 1) % 4], 0x0b)
                        ^ m(a[(r + 2) % 4], 0x0d)
                        ^ m(a[(r + 3) % 4], 0x09);
                }
            }
        }
    }
}

/// Násobenie v GF(2¹²⁸) pre GHASH (NIST SP 800-38D 6.3, algoritmus 1) po bitoch.
pub(super) fn gf128_nasob(x: u128, y: u128) -> u128 {
    const R: u128 = 0xe1 << 120;
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        let bit = (x >> (127 - i)) & 1;
        z ^= v & 0u128.wrapping_sub(bit);
        let lsb = v & 1;
        v = (v >> 1) ^ (R & 0u128.wrapping_sub(lsb));
    }
    z
}

/// Celé AES-GCM po starom (12 B nonce): (šifrový text, značka).
pub(super) fn gcm(kluc: &[u8], nonce: &[u8; 12], aad: &[u8], data: &[u8]) -> (Vec<u8>, [u8; 16]) {
    let k = kola(kluc);
    let mut h = [0u8; 16];
    blok(&k, &mut h);
    let h = u128::from_be_bytes(h);
    let mut sifra = data.to_vec();
    for (i, kus) in sifra.chunks_mut(16).enumerate() {
        let mut b = [0u8; 16];
        b[..12].copy_from_slice(nonce);
        b[12..].copy_from_slice(&(2u32.wrapping_add(i as u32)).to_be_bytes());
        blok(&k, &mut b);
        for (x, y) in kus.iter_mut().zip(b) {
            *x ^= y;
        }
    }
    let mut y = 0u128;
    for cast in [aad, &sifra[..]] {
        for kus in cast.chunks(16) {
            let mut b = [0u8; 16];
            b[..kus.len()].copy_from_slice(kus);
            y = gf128_nasob(y ^ u128::from_be_bytes(b), h);
        }
    }
    let dlzky = ((aad.len() as u128 * 8) << 64) | (sifra.len() as u128 * 8);
    let s = gf128_nasob(y ^ dlzky, h);
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    blok(&k, &mut j0);
    (sifra, (u128::from_be_bytes(j0) ^ s).to_be_bytes())
}
