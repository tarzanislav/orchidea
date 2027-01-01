//! Kryptografia ORCHIDEA – vlastné šifry a odtlačky podľa textu noriem (A12, šifrované spojenie s webom).
//!
//! | Modul | Čo | Norma |
//! |---|---|---|
//! | [`sha2`] | odtlačky SHA-256, SHA-384, SHA-512 | FIPS 180-4 |
//! | [`hmac`] | overovací kód správy | RFC 2104, FIPS 198-1 |
//! | [`hkdf`] | odvodenie kľúčov (TLS 1.3) | RFC 5869 |
//! | [`pbkdf2`] | kľúč z hesla PBKDF2-HMAC-SHA-256 (záloha kľúčov, H500) | RFC 8018, SP 800-132 |
//! | [`ec`] | overenie podpisu ECDSA na P-256 a P-384 | FIPS 186-5, SP 800-186, SEC 1 |
//! | [`p256`] | dohoda o kľúči ECDH na P-256 (secp256r1) v konštantnom čase, úplné vzorce | FIPS 186-5 A.2.1, SEC 1, SP 800-56A, RFC 8446 |
//! | [`p384`] | dohoda o kľúči ECDH a podpis ECDSA na P-384 (secp384r1) v konštantnom čase, úplné vzorce | FIPS 186-5, SEC 1, SP 800-56A, RFC 8446, RFC 8422, RFC 6979 |
//! | [`slhdsa`] | podpis SLH-DSA-SHA2-128s postavený len na SHA-256 (H500) | FIPS 205 |
//! | [`dvojpodpis`] | podpis aktualizácií: ECDSA P-384 a SLH-DSA naraz, platia len oba (H500) | `docs/dvojpodpis.md` |
//! | [`rsa`] | overenie podpisu RSA (PKCS #1 v1.5, PSS) | RFC 8017 |
//! | [`velke`] | veľké čísla, Montgomeryho násobenie (RSA, ECDSA – len verejné údaje) | Montgomery 1985 |
//! | [`aes`] | bloková šifra AES-128/256 (aj dešifrovanie), GCM a dešifrovanie CBC (HLS), v konštantnom čase – softvér (bitslicing, GHASH násobením s medzerami), ARMv8 Crypto, AES-NI (H56) | FIPS 197, NIST SP 800-38D, SP 800-38A |
//!
//! Každý modul má skúšky s vektormi z noriem (nezávislý rozhodca); okrajové prípady (zlé body, zmenené značky a podpisy,
//! BER, dĺžky) skúšajú vektory Wycheproof (C2SP) v `tests/wycheproof.rs` (A12-W). Overenie podpisov (ECDSA, RSA)
//! pracuje len s verejnými údajmi. X25519 a ChaCha20-Poly1305 sú zatiaľ v balíku
//! zabezpečeného spojenia zariadení (KORENE) a presunú sa sem.
//!
//! **Nebezpečný kód** (`unsafe`) je len v `aes/arm.rs` a `aes/x86.rs`: vnútorné funkcie procesora
//! (`core::arch`) pre AES a polynomické násobenie, volané až po overení schopností procesora za behu (H56).

#![deny(unsafe_code)]

pub mod aes;
pub mod dvojpodpis;
pub mod ec;
pub mod hkdf;
pub mod hmac;
pub mod p256;
pub mod p384;
pub mod pbkdf2;
pub mod rsa;
pub mod sha2;
pub mod slhdsa;
pub mod velke;

/// Odtlačok (hash) so spoločným rozhraním pre HMAC, HKDF a prepis výmeny TLS.
pub trait Odtlacok: Clone {
    /// dĺžka výsledku v bajtoch
    const DLZKA: usize;
    /// dĺžka bloku v bajtoch (HMAC)
    const BLOK: usize;
    fn novy() -> Self;
    fn pridaj(&mut self, data: &[u8]);
    fn hotovo(self) -> Vec<u8>;

    /// Odtlačok celých údajov naraz.
    fn z(data: &[u8]) -> Vec<u8> {
        let mut h = Self::novy();
        h.pridaj(data);
        h.hotovo()
    }
}

/// Porovnanie v konštantnom čase (overovacie kódy, značky) – čas nezávisí od toho, kde sa líšia.
pub fn rovnake(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |r, (x, y)| r | (x ^ y)) == 0
}

/// Prepíše tajné bajty nulami, keď už netreba. Bez `unsafe` ide len o najlepšiu snahu – `black_box` bráni prekladaču
/// zápis vynechať, kópie v registroch a na zásobníku však ostať môžu.
pub fn zotri(b: &mut [u8]) {
    b.fill(0);
    std::hint::black_box(b);
}
