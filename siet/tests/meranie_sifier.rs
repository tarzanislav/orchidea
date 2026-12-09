//! H56: mikromeranie šifier záznamov TLS – AES-GCM každou dostupnou cestou (softvér, ARMv8 Crypto, AES-NI)
//! a ChaCha20-Poly1305; ručne na PC alebo na krabičke:
//! `cargo test --release -p orchidea-siet --test meranie_sifier -- --ignored --nocapture --test-threads=1`

use orchidea_kryptografia::aes::{AesGcm, Cesta, DesifrovanieCbc};
use std::time::Instant;

/// Opakuje `f`, kým neprejde aspoň 0,3 s (najmenej raz); vráti čas jedného volania v µs.
fn cas_us(mut f: impl FnMut()) -> f64 {
    let t = Instant::now();
    let mut n = 0u32;
    while n == 0 || t.elapsed().as_secs_f64() < 0.3 {
        f();
        n += 1;
    }
    t.elapsed().as_secs_f64() * 1e6 / n as f64
}

type Zasifruj<'a> = &'a mut dyn FnMut(&mut [u8]) -> [u8; 16];
type Desifruj<'a> = &'a mut dyn FnMut(&mut [u8], &[u8; 16]) -> bool;

fn riadok(meno: &str, n: usize, z: Zasifruj<'_>, d: Desifruj<'_>) {
    let mut data = vec![0x5au8; n];
    let zas = cas_us(|| {
        z(&mut data);
    });
    let mut sifra = vec![0x5au8; n];
    let t = z(&mut sifra);
    let mut kopia = sifra.clone();
    let des = cas_us(|| {
        kopia.copy_from_slice(&sifra);
        assert!(d(&mut kopia, &t));
    });
    println!(
        "{meno:<26} {:>5} KB  zašifruj {:>9.1} µs ({:>7.1} MB/s)  dešifruj {:>9.1} µs ({:>7.1} MB/s)",
        n >> 10,
        zas,
        n as f64 / zas,
        des,
        n as f64 / des
    );
}

#[test]
#[ignore]
fn meranie_aead() {
    let nonce = [7u8; 12];
    let aad = [0x17u8, 3, 3, 0x40, 0x11];
    println!("zistená cesta AES: {}", Cesta::zistena().meno());
    for n in [16usize << 10, 1 << 20] {
        for c in Cesta::VSETKY.into_iter().filter(|c| c.dostupna()) {
            for (bity, kluc) in [(128, vec![1u8; 16]), (256, vec![2u8; 32])] {
                let g = AesGcm::s_cestou(&kluc, c).unwrap();
                riadok(
                    &format!("AES-{bity}-GCM ({})", c.meno()),
                    n,
                    &mut |d| g.zasifruj(&nonce, &aad, d),
                    &mut |d, t| g.desifruj(&nonce, &aad, d, t).is_ok(),
                );
            }
        }
        let k = [3u8; 32];
        riadok(
            "ChaCha20-Poly1305",
            n,
            &mut |d| sklenik_korene::zasifruj(&k, &nonce, &aad, d),
            &mut |d, t| sklenik_korene::desifruj(&k, &nonce, &aad, d, t).is_ok(),
        );
    }
}

#[test]
#[ignore]
fn meranie_cbc() {
    for n in [16usize << 10, 1 << 20] {
        let mut data = vec![0x5au8; n];
        let us = cas_us(|| {
            DesifrovanieCbc::nove(&[1u8; 16], &[0u8; 16]).unwrap().desifruj(&mut data).unwrap();
        });
        println!(
            "AES-128-CBC dešifruj ({}) {:>5} KB {:>9.1} µs ({:>7.1} MB/s)",
            Cesta::zistena().meno(),
            n >> 10,
            us,
            n as f64 / us
        );
    }
}

/// H128: cena dešifrovania filmu – 60 s toku 8 Mb/s (60 MB) v záznamoch TLS po 16 KB (RFC 8446 §5.1, plné záznamy)
/// každou dostupnou cestou AES-GCM a ChaCha20-Poly1305; výsledok v µs procesora na 1 s obsahu (najrýchlejší z 3).
#[test]
#[ignore]
fn cena_filmu_8_mbs() {
    let (sekund, zaznam) = (60usize, 16usize << 10);
    let zaznamov = sekund * 8_000_000 / 8 / zaznam;
    let nonce = [9u8; 12];
    let aad = [0x17u8, 3, 3, 0x40, 0x11];
    let mut sifra = vec![0x3cu8; zaznam];
    let mut kopia = vec![0u8; zaznam];
    let mut meraj = |meno: &str, z: Zasifruj<'_>, d: Desifruj<'_>| {
        let t = z(&mut sifra);
        let najlepsi = (0..3)
            .map(|_| {
                let od = Instant::now();
                for _ in 0..zaznamov {
                    kopia.copy_from_slice(&sifra);
                    assert!(d(&mut kopia, &t));
                }
                od.elapsed().as_secs_f64()
            })
            .fold(f64::MAX, f64::min);
        println!("TLS 8 Mb/s {meno:<24} {:>8.0} µs/s", najlepsi * 1e6 / sekund as f64);
    };
    for c in Cesta::VSETKY.into_iter().filter(|c| c.dostupna()) {
        let g = AesGcm::s_cestou(&[1u8; 16], c).unwrap();
        meraj(&format!("AES-128-GCM ({})", c.meno()), &mut |d| g.zasifruj(&nonce, &aad, d), &mut |d, t| {
            g.desifruj(&nonce, &aad, d, t).is_ok()
        });
    }
    let k = [3u8; 32];
    meraj("ChaCha20-Poly1305", &mut |d| sklenik_korene::zasifruj(&k, &nonce, &aad, d), &mut |d, t| {
        sklenik_korene::desifruj(&k, &nonce, &aad, d, t).is_ok()
    });
}
