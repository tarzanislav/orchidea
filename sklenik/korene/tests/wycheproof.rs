//! Skúšky X25519 a ChaCha20-Poly1305 vektormi **Wycheproof (C2SP)** – úloha A12-W, 4. 12. 2026.
//!
//! Tie isté funkcie používa klient TLS (`siet/src/tls.rs` – podiel kľúča X25519 v ClientHello,
//! `siet/src/tls12.rs` – ECDHE X25519 a sady ChaCha20-Poly1305 v TLS 1.2). Súbory sú nezmenené originály
//! (`kryptografia/tests/wycheproof/zdroj.json`), zahrnuté cez `include_str!` – bežia aj vo WASI.
//!
//! **Rozhodnutia pre `acceptable` v X25519** (výsledok musí byť vždy ten istý):
//! - `ZeroSharedSecret` (bod malého rádu, aj nekanonický zápis) – **odmietame**: [`spolocne_tajomstvo`] vráti
//!   `None` (RFC 7748 6.1, RFC 8446 7.4.2 – nulové tajomstvo sa musí odmietnuť). Samotná funkcia [`x25519`]
//!   aj tak musí dať presne nuly.
//! - ostatné (`Twist`, `NonCanonicalPublic`, `SmallPublicKey`, `SpecialPublicKey`, `EdgeCase*`, `Ktv`) –
//!   **prijímame** a počítame podľa RFC 7748 5: najvyšší bit u sa maskuje, nekanonické u (≥ p) sa berie
//!   modulo p, bod na zvrate (twist) je pri X25519 v poriadku – Montgomeryho rebrík počíta len so súradnicou u.

#[path = "../../../kryptografia/tests/wycheproof/citac.rs"]
mod citac;

use citac::{Ocakavane, Pocty, Subor, cislo, text};
use sklenik_korene::{desifruj, spolocne_tajomstvo, x25519, zasifruj};

macro_rules! vektory {
    ($m:literal) => {
        ($m, include_str!(concat!("../../../kryptografia/tests/wycheproof/", $m)))
    };
}

/// Príznaky `acceptable`, pri ktorých tajomstvo prijímame (pozri hlavičku súboru).
const X25519_PRIJATE: [&str; 9] = [
    "Twist",
    "NonCanonicalPublic",
    "SmallPublicKey",
    "SpecialPublicKey",
    "EdgeCaseMultiplication",
    "EdgeCaseShared",
    "Ktv",
    "LowOrderPublic",
    "ZeroSharedSecret",
];

#[test]
fn wycheproof_x25519() {
    let (meno, obsah) = vektory!("x25519_test.json");
    let s = Subor::nacitaj(meno, obsah, "XDH", "xdh_comp_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        assert_eq!(text(v.skupina, "curve"), "curve25519");
        let (k, u) = (v.hex("private"), v.hex("public"));
        let (Ok(k), Ok(u)) = (<[u8; 32]>::try_from(k.as_slice()), <[u8; 32]>::try_from(u.as_slice())) else {
            p.preskoc("kľúč inej dĺžky ako 32 B – rozhranie ho nevie vyjadriť (RFC 7748 5)");
            continue;
        };
        let vysledok = x25519(&k, &u);
        let tajomstvo = spolocne_tajomstvo(&k, &u);
        let sedi = vysledok[..] == v.hex("shared")[..] && tajomstvo.is_none_or(|t| t == vysledok);
        if !sedi {
            p.zhoda(&v, false, "výsledok X25519 nesedí");
            continue;
        }
        let prijatelny = match v.ocakavane {
            Ocakavane::Prijatelny if v.priznaky.iter().all(|x| X25519_PRIJATE.contains(&x.as_str())) => {
                !v.ma_priznak("ZeroSharedSecret")
            }
            Ocakavane::Prijatelny => {
                p.zhoda(&v, false, "nerozhodnutý príznak – treba doplniť rozhodnutie");
                continue;
            }
            _ => false,
        };
        // platný vektor musí prejsť (nulové tajomstvo platné nie je), prijateľný podľa rozhodnutia vyššie
        p.vyhodnot(
            &v,
            tajomstvo.is_some(),
            prijatelny,
            if tajomstvo.is_some() { "prijaté" } else { "odmietnuté" },
        );
    }
    p.hotovo(&s);
}

#[test]
fn wycheproof_chacha20_poly1305() {
    let (meno, obsah) = vektory!("chacha20_poly1305_test.json");
    let s = Subor::nacitaj(meno, obsah, "CHACHA20-POLY1305", "aead_test_schema_v1.json");
    let mut p = Pocty::novy(&s);
    for v in s.vektory() {
        assert_eq!((cislo(v.skupina, "keySize"), cislo(v.skupina, "tagSize")), (256, 128));
        let (kluc, iv, aad) = (v.hex("key"), v.hex("iv"), v.hex("aad"));
        let (msg, ct, tag) = (v.hex("msg"), v.hex("ct"), v.hex("tag"));
        let kluc: [u8; 32] = kluc.as_slice().try_into().expect("kľúč 32 B");
        let Ok(nonce) = <[u8; 12]>::try_from(iv.as_slice()) else {
            p.preskoc("nonce inej dĺžky ako 96 bitov – rozhranie berie len 12 B (RFC 8439 2.8, RFC 7905 2)");
            continue;
        };
        let Ok(znacka) = <[u8; 16]>::try_from(tag.as_slice()) else {
            p.preskoc("značka inej dĺžky ako 16 B – rozhranie ju nevie vyjadriť");
            continue;
        };
        // značka sa overí pred dešifrovaním; pri zlej značke ostanú údaje nezmenené
        let mut d = ct.clone();
        let vysledok = desifruj(&kluc, &nonce, &aad, &mut d, &znacka);
        match v.ocakavane {
            Ocakavane::Platny => {
                let mut z = msg.clone();
                let nova = zasifruj(&kluc, &nonce, &aad, &mut z);
                let sedi = vysledok.is_ok() && d == msg && z == ct && nova == znacka;
                p.zhoda(&v, sedi, "šifrovanie alebo dešifrovanie nesedí");
            }
            _ => p.vyhodnot(&v, vysledok.is_ok() || d != ct, false, "zlá značka prijatá alebo údaje zmenené"),
        }
    }
    p.hotovo(&s);
}
