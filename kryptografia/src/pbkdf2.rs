//! Kľúč z hesla **PBKDF2-HMAC-SHA-256** podľa **RFC 8018** (5.2) a **NIST SP 800-132** – na zašifrovanie zálohy kľúčov
//! heslom (H500). Počet krokov spomalí skúšanie hesiel; záloha si ho nesie v sebe.
//!
//! HMAC (RFC 2104) s tým istým heslom sa opakuje státisíckrát, preto sa stav po bloku K ⊕ ipad a K ⊕ opad spočíta raz
//! a každý ďalší krok sú len dva bloky SHA-256.

use crate::Odtlacok;
use crate::sha2::Sha256;

/// Osem slov stavu SHA-256 ako posledný blok: 32 bajtov údajov, bit 1, nuly a dĺžka (64 + 32) · 8 bitov.
fn blok(slova: &[u32; 8]) -> [u8; 64] {
    let mut b = [0u8; 64];
    for (c, s) in b.chunks_exact_mut(4).zip(slova) {
        c.copy_from_slice(&s.to_be_bytes());
    }
    b[32] = 0x80;
    b[56..].copy_from_slice(&(96u64 * 8).to_be_bytes());
    b
}

/// Odvodí `von.len()` bajtov z hesla a soli po `kroky` krokoch (0 sa berie ako 1).
pub fn pbkdf2_sha256(heslo: &[u8], sol: &[u8], kroky: u32, von: &mut [u8]) {
    // kľúč HMAC: dlhší ako blok sa zahašuje, kratší doplní nulami (RFC 2104, 2)
    let mut k = [0u8; 64];
    if heslo.len() > 64 {
        k[..32].copy_from_slice(&Sha256::z(heslo));
    } else {
        k[..heslo.len()].copy_from_slice(heslo);
    }
    let stav = |x: u8| {
        let mut h = Sha256::POCIATOK;
        Sha256::spracuj(&mut h, &k.map(|b| b ^ x));
        h
    };
    let (vnutorny, vonkajsi) = (stav(0x36), stav(0x5c));
    let hmac = |b: &[u8; 64]| {
        let mut h = vnutorny;
        Sha256::spracuj(&mut h, b);
        let mut v = vonkajsi;
        Sha256::spracuj(&mut v, &blok(&h));
        v
    };
    for (i, kus) in von.chunks_mut(32).enumerate() {
        // U₁ = HMAC(heslo, soľ ‖ INT(i)), Uⱼ = HMAC(heslo, Uⱼ₋₁), T = U₁ ⊕ U₂ ⊕ …
        let mut m = crate::hmac::Hmac::<Sha256>::novy(heslo);
        m.pridaj(sol);
        m.pridaj(&(i as u32 + 1).to_be_bytes());
        let prvy = m.hotovo();
        let mut u: [u32; 8] = std::array::from_fn(|j| {
            u32::from_be_bytes([prvy[4 * j], prvy[4 * j + 1], prvy[4 * j + 2], prvy[4 * j + 3]])
        });
        let mut t = u;
        for _ in 1..kroky {
            u = hmac(&blok(&u));
            for (x, y) in t.iter_mut().zip(u) {
                *x ^= y;
            }
        }
        for (c, s) in kus.chunks_mut(4).zip(t) {
            c.copy_from_slice(&s.to_be_bytes()[..c.len()]);
        }
    }
    crate::zotri(&mut k);
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::sha2::z_hex as hx;

    /// Vzory RFC 7914 kap. 11 (PBKDF2-HMAC-SHA-256) a hodnoty nezávislého výpočtu (Python `hashlib.pbkdf2_hmac`).
    #[test]
    fn vzory_rfc7914() {
        let ako = |heslo: &[u8], sol: &[u8], kroky, dlzka| {
            let mut v = vec![0u8; dlzka];
            pbkdf2_sha256(heslo, sol, kroky, &mut v);
            v
        };
        assert_eq!(
            ako(b"passwd", b"salt", 1, 64),
            hx("55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
                49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783")
        );
        assert_eq!(
            ako(b"Password", b"NaCl", 80_000, 64),
            hx("4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56\
                a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d")
        );
        // heslo dlhšie ako blok, soľ s diakritikou, dĺžka mimo násobku 32 (hashlib)
        assert_eq!(ako(&[b'h'; 65], "soľ".as_bytes(), 3, 20), hx("13ef47be0c87439999fa87437ba94f4bce511dc6"));
        assert_eq!(
            ako(&[b'h'; 64], b"", 1000, 33),
            hx("7aa3c496c3bf84947e73770dc291f038b25e76b5c62635e200065f33a25faf23d7")
        );
    }
}
