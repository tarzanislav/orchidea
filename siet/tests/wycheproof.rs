//! Skúšky overenia podpisu ECDSA vektormi **Wycheproof (C2SP)** – úloha A12-W, 4. 12. 2026.
//!
//! Podpis ECDSA prichádza v TLS (CertificateVerify, ServerKeyExchange) aj v certifikátoch v DER
//! (ECDSA-Sig-Value, RFC 8446 4.2.3, RFC 5480). Vektory preto idú **celou cestou overenia**, ako ju použije
//! klient TLS: [`Overenie::over_podpis`] (TLS 1.3 – schéma viazaná na krivku) a
//! [`Overenie::over_podpis_tls12`] (TLS 1.2 – odtlačok podľa schémy, ľubovoľná krivka): rozbor DER (len presné
//! DER – každé BER, zlá dĺžka, záporné či neminimálne celé číslo, cudzí typ alebo údaje navyše sa odmietnu),
//! odtlačok správy, rozsah r a s a aritmetika krivky (`orchidea_kryptografia::ec`). Súbory sú nezmenené originály
//! (`kryptografia/tests/wycheproof/zdroj.json`), zahrnuté cez `include_str!` – bežia aj vo WASI.
//!
//! Súbory ECDSA nemajú výsledok `acceptable` – BER a ostatné voľnosti sú `invalid` a musia sa odmietnuť.

#[path = "../../kryptografia/tests/wycheproof/citac.rs"]
mod citac;

use citac::{Ocakavane, Pocty, Subor, text};
use orchidea_siet::tls::{Overovac, VerejnyKluc};
use orchidea_siet::x509::Overenie;

macro_rules! vektory {
    ($m:literal) => {
        ($m, include_str!(concat!("../../kryptografia/tests/wycheproof/", $m)))
    };
}

/// OID id-ecPublicKey (RFC 5480 2.1.1) – obsah bez značky, ako ho uloží rozbor certifikátu.
const OID_EC: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];

/// Parametre kľúča = celé TLV OID krivky (RFC 5480 2.1.1.1).
fn oid_krivky(krivka: &str) -> Vec<u8> {
    match krivka {
        "secp256r1" => vec![0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07],
        "secp384r1" => vec![0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22],
        "secp521r1" => vec![0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23],
        iny => panic!("krivka {iny}"),
    }
}

/// `tls13` = schéma TLS 1.3 (`None`, ak ju TLS 1.3 pre túto krivku nemá), `tls12` = schéma TLS 1.2.
fn ecdsa((meno, obsah): (&'static str, &str), krivka: &str, sha: &str, tls13: Option<u16>, tls12: u16) {
    let s = Subor::nacitaj(meno, obsah, "ECDSA", "ecdsa_verify_schema_v1.json");
    let overenie = Overenie::nove(&[], 0).0;
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        let k = v.skupina.kluc("publicKey").expect("publicKey");
        assert_eq!((text(k, "curve"), text(v.skupina, "sha")), (krivka.to_string(), sha.to_string()));
        let kluc = VerejnyKluc {
            algoritmus: OID_EC.to_vec(),
            parametre: oid_krivky(krivka),
            kluc: citac::hex(&text(k, "uncompressed")),
        };
        let (sprava, podpis) = (v.hex("msg"), v.hex("sig"));
        let r12 = overenie.over_podpis_tls12(&kluc, tls12, &sprava, &podpis);
        let mut prijate = r12.is_ok();
        let mut popis = format!("TLS 1.2: {r12:?}");
        if let Some(schema) = tls13 {
            // obe cesty musia rozhodnúť rovnako
            let r13 = overenie.over_podpis(&kluc, schema, &sprava, &podpis);
            if r13.is_ok() != prijate {
                p.zhoda(&v, false, &format!("TLS 1.3 {r13:?} a TLS 1.2 {r12:?} rozhodli inak"));
                continue;
            }
            prijate &= r13.is_ok();
            popis = format!("TLS 1.3: {r13:?}");
        }
        assert_ne!(v.ocakavane, Ocakavane::Prijatelny, "{meno}: ECDSA nemá prijateľné vektory");
        p.vyhodnot(&v, prijate, false, &popis);
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_ecdsa_p256_sha256() {
    // ecdsa_secp256r1_sha256 (RFC 8446 4.2.3)
    ecdsa(vektory!("ecdsa_secp256r1_sha256_test.json"), "secp256r1", "SHA-256", Some(0x0403), 0x0403);
}

#[test]
fn wycheproof_ecdsa_p384_sha384() {
    // ecdsa_secp384r1_sha384
    ecdsa(vektory!("ecdsa_secp384r1_sha384_test.json"), "secp384r1", "SHA-384", Some(0x0503), 0x0503);
}

#[test]
fn wycheproof_ecdsa_p521_sha512() {
    // P-521 len v certifikátoch a TLS 1.2 (ecdsa + sha512); TLS 1.3 klient schému 0x0603 neponúka
    ecdsa(vektory!("ecdsa_secp521r1_sha512_test.json"), "secp521r1", "SHA-512", None, 0x0603);
}

#[test]
fn wycheproof_ecdsa_p256_sha512() {
    // odtlačok dlhší ako rád krivky – skrátenie na bity(n) (FIPS 186-5 6.4.2 krok 3)
    ecdsa(vektory!("ecdsa_secp256r1_sha512_test.json"), "secp256r1", "SHA-512", None, 0x0603);
}
