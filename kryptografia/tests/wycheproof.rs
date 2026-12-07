//! Skúšky vlastnej kryptografie vektormi **Wycheproof (C2SP)** – úloha A12-W, 4. 12. 2026.
//!
//! Okrajové prípady, ktoré vektory z noriem nepokrývajú: zmenené značky AEAD, body mimo krivky a na zvrate
//! (twist), zdvojenia v Jakobiho súradniciach, zlé doplnenie PKCS #1 (padding – BER, cudzie DigestInfo, bez NULL),
//! zmenené podpisy PSS, preťaženie dĺžky HKDF. Súbory sú nezmenené originály (`wycheproof/zdroj.json`, commit
//! a SHA-256), zahrnuté cez `include_str!` – skúšky nečítajú súbory, bežia aj vo WASI.
//!
//! **Rozhodnutia pre `acceptable`** (výsledok musí byť vždy ten istý):
//! - ECDH `CompressedPoint` – **odmietame**: TLS 1.3 prenáša len nekomprimovaný bod (RFC 8446 4.2.8.2),
//!   v TLS 1.2 je kompresia zrušená (RFC 8422 5.1.2); rozhranie berie len 04 ‖ X ‖ Y.
//! - RSA PKCS #1 v1.5 `MissingNull` – **odmietame**: v EMSA-PKCS1-v1_5 musia mať parametre odtlačku hodnotu
//!   NULL (RFC 8017 9.2 pozn. 1 a príloha B.1); porovnáva sa celé zakódovanie, nie rozbor.
//!
//! X25519 a ChaCha20-Poly1305 skúša `sklenik/korene/tests/wycheproof.rs`, ECDSA s podpisom v DER celou cestou
//! overenia TLS `siet/tests/wycheproof.rs`.

#[path = "wycheproof/citac.rs"]
mod citac;

use citac::{Ocakavane, Pocty, Subor, Vektor, cislo, kladne_cislo, text};
use orchidea_kryptografia::aes::{AesGcm, Cesta};
use orchidea_kryptografia::hmac::Hmac;
use orchidea_kryptografia::rsa::Kluc;
use orchidea_kryptografia::sha2::{Sha256, Sha384, Sha512};
use orchidea_kryptografia::{Odtlacok, hkdf, p256, p384, rovnake};

macro_rules! vektory {
    ($m:literal) => {
        ($m, include_str!(concat!("wycheproof/", $m)))
    };
}

// ---- AES-GCM (FIPS 197, SP 800-38D) ----

/// H56: všetky cesty, ktoré tento procesor vie (softvér vždy, na x86-64 a aarch64 s inštrukciami aj hardvér) –
/// každá musí prejsť tými istými vektormi.
#[test]
fn wycheproof_aes_gcm() {
    let cesty: Vec<Cesta> = Cesta::VSETKY.into_iter().filter(|c| c.dostupna()).collect();
    assert!(cesty.contains(&Cesta::Softver));
    for c in cesty {
        println!("AES-GCM cesta {}:", c.meno());
        wycheproof_aes_gcm_cestou(c);
    }
}

fn wycheproof_aes_gcm_cestou(cesta: Cesta) {
    let (meno, obsah) = vektory!("aes_gcm_test.json");
    let s = Subor::nacitaj(meno, obsah, "AES-GCM", "aead_test_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        let (kluc, iv, aad) = (v.hex("key"), v.hex("iv"), v.hex("aad"));
        let (msg, ct, tag) = (v.hex("msg"), v.hex("ct"), v.hex("tag"));
        assert_eq!(cislo(v.skupina, "tagSize"), 128, "{meno}: značky sú 16 B");
        let Some(gcm) = AesGcm::s_cestou(&kluc, cesta) else {
            // rozhranie musí iný kľúč ako 16 alebo 32 B odmietnuť (TLS AES-192 nemá)
            assert_eq!(kluc.len(), 24, "{meno}: {} – odmietnutý kľúč", v.popis());
            p.preskoc("AES-192 – rozhranie kľúč 24 B odmietne (TLS ho nemá)");
            continue;
        };
        let Ok(nonce) = <[u8; 12]>::try_from(iv.as_slice()) else {
            p.preskoc("IV inej dĺžky ako 96 bitov – rozhranie berie len 12 B (RFC 8446 5.3, RFC 5288 3)");
            continue;
        };
        // dešifrovanie: značka sa overí pred dešifrovaním; pri zlej značke ostanú údaje nezmenené
        let mut d = ct.clone();
        let vysledok = gcm.desifruj(&nonce, &aad, &mut d, &tag);
        match v.ocakavane {
            Ocakavane::Platny => {
                let mut z = msg.clone();
                let znacka = gcm.zasifruj(&nonce, &aad, &mut z);
                let sedi = vysledok.is_ok() && d == msg && z == ct && znacka[..] == tag[..];
                p.zhoda(&v, sedi, "šifrovanie alebo dešifrovanie nesedí");
            }
            _ => p.vyhodnot(&v, vysledok.is_ok() || d != ct, false, "zlá značka prijatá alebo údaje zmenené"),
        }
    }
    p.hotovo(&s);
}

// ---- HMAC (RFC 2104, FIPS 198-1) ----

fn hmac<H: Odtlacok>((meno, obsah): (&'static str, &str), algoritmus: &str) {
    let s = Subor::nacitaj(meno, obsah, algoritmus, "mac_test_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        // skrátená značka (tagSize < dĺžka odtlačku) = začiatok celej značky
        let dlzka = cislo(v.skupina, "tagSize") as usize / 8;
        let mac = Hmac::<H>::z(&v.hex("key"), &v.hex("msg"));
        p.vyhodnot(&v, rovnake(&mac[..dlzka], &v.hex("tag")), false, "značka nesedí");
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_hmac_sha256() {
    hmac::<Sha256>(vektory!("hmac_sha256_test.json"), "HMACSHA256");
}

#[test]
fn wycheproof_hmac_sha384() {
    hmac::<Sha384>(vektory!("hmac_sha384_test.json"), "HMACSHA384");
}

// ---- HKDF (RFC 5869) ----

/// Odmietne `rozsir` dĺžku nad 255 · HashLen? `rozsir` ju odmieta tvrdením (assert) – zachytiť sa dá len
/// s odvíjaním paniky (bez neho, napr. vo WASI, vráti `None` a vektor sa preskočí).
#[cfg(panic = "unwind")]
fn odmietne_dlzku<H: Odtlacok>(prk: &[u8], info: &[u8], dlzka: usize) -> Option<bool> {
    Some(std::panic::catch_unwind(|| hkdf::rozsir::<H>(prk, info, dlzka)).is_err())
}

#[cfg(not(panic = "unwind"))]
fn odmietne_dlzku<H: Odtlacok>(_: &[u8], _: &[u8], _: usize) -> Option<bool> {
    None
}

fn hkdf_vektory<H: Odtlacok>((meno, obsah): (&'static str, &str), algoritmus: &str) {
    let s = Subor::nacitaj(meno, obsah, algoritmus, "hkdf_test_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        let prk = hkdf::extrahuj::<H>(&v.hex("salt"), &v.hex("ikm"));
        let (info, dlzka) = (v.hex("info"), v.cislo("size") as usize);
        if dlzka > 255 * H::DLZKA {
            // RFC 5869 2.3: L ≤ 255 · HashLen
            match odmietne_dlzku::<H>(&prk, &info, dlzka) {
                Some(odmietnute) => p.vyhodnot(&v, !odmietnute, false, "príliš dlhý výstup prijatý"),
                None => p.preskoc("dĺžka nad 255 · HashLen – tvrdenie sa bez odvíjania paniky nedá zachytiť"),
            }
            continue;
        }
        let okm = hkdf::rozsir::<H>(&prk, &info, dlzka);
        p.vyhodnot(&v, okm == v.hex("okm"), false, "OKM nesedí");
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_hkdf_sha256() {
    hkdf_vektory::<Sha256>(vektory!("hkdf_sha256_test.json"), "HKDF-SHA-256");
}

#[test]
fn wycheproof_hkdf_sha384() {
    hkdf_vektory::<Sha384>(vektory!("hkdf_sha384_test.json"), "HKDF-SHA-384");
}

// ---- ECDH P-256 a P-384 v konštantnom čase (SEC 1, SP 800-56A) ----

/// Rozhodnutie pre `acceptable` v ECDH: komprimovaný bod odmietame (pozri hlavičku súboru).
fn ecdh_prijatelny(v: &Vektor, p: &mut Pocty) -> Option<bool> {
    if v.priznaky.iter().all(|x| x == "CompressedPoint" || x == "CompressedPublic") {
        Some(false)
    } else {
        p.zhoda(v, false, "nerozhodnutý príznak – treba doplniť rozhodnutie");
        None
    }
}

fn ecdh<const D: usize>(
    (meno, obsah): (&'static str, &str),
    krivka: &str,
    spolocne: fn(&[u8; D], &[u8]) -> Option<[u8; D]>,
) {
    let s = Subor::nacitaj(meno, obsah, "ECDH", "ecdh_ecpoint_test_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        assert_eq!(text(v.skupina, "curve"), krivka);
        let d = kladne_cislo(&text(v.test, "private"));
        assert!(d.len() <= D, "{meno}: {} – dlhý tajný kľúč", v.popis());
        let mut tajny = [0u8; D];
        tajny[D - d.len()..].copy_from_slice(&d);
        let r = spolocne(&tajny, &v.hex("public"));
        let prijatelny = match v.ocakavane {
            Ocakavane::Prijatelny => match ecdh_prijatelny(&v, &mut p) {
                Some(x) => x,
                None => continue,
            },
            _ => false,
        };
        // prijatý bod musí dať presne očakávané tajomstvo
        let sedi = r.is_none_or(|t| t[..] == v.hex("shared")[..]);
        if !sedi {
            p.zhoda(&v, false, "spoločné tajomstvo nesedí");
            continue;
        }
        p.vyhodnot(&v, r.is_some(), prijatelny, if r.is_some() { "bod prijatý" } else { "bod odmietnutý" });
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_ecdh_p256() {
    ecdh::<32>(vektory!("ecdh_secp256r1_ecpoint_test.json"), "secp256r1", p256::spolocne_tajomstvo);
}

#[test]
fn wycheproof_ecdh_p384() {
    ecdh::<48>(vektory!("ecdh_secp384r1_ecpoint_test.json"), "secp384r1", p384::spolocne_tajomstvo);
}

// ---- RSA PKCS #1 v1.5 a RSASSA-PSS (RFC 8017) ----

fn rsa_kluc(skupina: &citac::Json) -> Kluc {
    let k = skupina.kluc("publicKey").expect("publicKey");
    let (n, e) = (kladne_cislo(&text(k, "modulus")), kladne_cislo(&text(k, "publicExponent")));
    let kluc = Kluc::novy(&n, &e).unwrap_or_else(|c| panic!("kľúč RSA odmietnutý: {c:?}"));
    assert_eq!(kluc.bity() as u64, cislo(skupina, "keySize"));
    kluc
}

fn rsa_pkcs1<H: Odtlacok>((meno, obsah): (&'static str, &str), sha: &str) {
    let s = Subor::nacitaj(meno, obsah, "RSASSA-PKCS1-v1_5", "rsassa_pkcs1_verify_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for (skupina, vektory) in s.po_skupinach() {
        assert_eq!(text(skupina, "sha"), sha);
        let k = rsa_kluc(skupina);
        for v in vektory {
            let r = k.over_pkcs1::<H>(&H::z(&v.hex("msg")), &v.hex("sig"));
            let prijatelny = match v.ocakavane {
                Ocakavane::Prijatelny if v.priznaky == ["MissingNull"] => false,
                Ocakavane::Prijatelny => {
                    p.zhoda(&v, false, "nerozhodnutý príznak – treba doplniť rozhodnutie");
                    continue;
                }
                _ => false,
            };
            p.vyhodnot(&v, r.is_ok(), prijatelny, &format!("{r:?}"));
        }
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_rsa_pkcs1_2048_sha256() {
    rsa_pkcs1::<Sha256>(vektory!("rsa_signature_2048_sha256_test.json"), "SHA-256");
}

#[test]
fn wycheproof_rsa_pkcs1_2048_sha384() {
    rsa_pkcs1::<Sha384>(vektory!("rsa_signature_2048_sha384_test.json"), "SHA-384");
}

#[test]
fn wycheproof_rsa_pkcs1_2048_sha512() {
    rsa_pkcs1::<Sha512>(vektory!("rsa_signature_2048_sha512_test.json"), "SHA-512");
}

#[test]
fn wycheproof_rsa_pkcs1_4096_sha256() {
    rsa_pkcs1::<Sha256>(vektory!("rsa_signature_4096_sha256_test.json"), "SHA-256");
}

fn rsa_pss<H: Odtlacok>((meno, obsah): (&'static str, &str), sha: &str) {
    let s = Subor::nacitaj(meno, obsah, "RSASSA-PSS", "rsassa_pss_verify_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for (skupina, vektory) in s.po_skupinach() {
        // MGF1 s tým istým odtlačkom ako podpis (RFC 8446 4.2.3: rsa_pss_rsae_*)
        assert_eq!((text(skupina, "sha"), text(skupina, "mgf")), (sha.to_string(), "MGF1".to_string()));
        assert_eq!(text(skupina, "mgfSha"), sha);
        let (k, sol) = (rsa_kluc(skupina), cislo(skupina, "sLen") as usize);
        for v in vektory {
            let r = k.over_pss::<H>(&H::z(&v.hex("msg")), &v.hex("sig"), sol);
            p.vyhodnot(&v, r.is_ok(), false, &format!("{r:?}"));
        }
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_rsa_pss_2048_sha256() {
    rsa_pss::<Sha256>(vektory!("rsa_pss_2048_sha256_mgf1_32_test.json"), "SHA-256");
}

#[test]
fn wycheproof_rsa_pss_2048_sha384() {
    rsa_pss::<Sha384>(vektory!("rsa_pss_2048_sha384_mgf1_48_test.json"), "SHA-384");
}

#[test]
fn wycheproof_rsa_pss_4096_sha512() {
    rsa_pss::<Sha512>(vektory!("rsa_pss_4096_sha512_mgf1_64_test.json"), "SHA-512");
}
