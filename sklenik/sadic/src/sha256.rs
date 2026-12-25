//! SHA-256 (FIPS 180-4) – distribúcie zverejňujú kontrolné súčty ISO práve v ňom. Zapisovač ním overí stiahnuté
//! ISO pred napálením, aby sa na kartu nezapísal poškodený súbor.
//!
//! H423: výpočet je spoločný s balíkom `orchidea-kryptografia` (jedna implementácia SHA-256 v celom systéme);
//! tu ostáva len pôvodné rozhranie zapisovača (priebežný výpočet, šestnástkový zápis, súčet z textu).

use orchidea_kryptografia::Odtlacok;

/// Priebežný výpočet SHA-256.
#[derive(Debug, Clone)]
pub struct Sha256(orchidea_kryptografia::sha2::Sha256);

impl Default for Sha256 {
    fn default() -> Self {
        Self::novy()
    }
}

impl Sha256 {
    pub fn novy() -> Sha256 {
        Sha256(orchidea_kryptografia::sha2::Sha256::novy())
    }

    pub fn pridaj(&mut self, data: &[u8]) -> &mut Self {
        self.0.pridaj(data);
        self
    }

    pub fn dokonci(&self) -> [u8; 32] {
        let mut v = [0u8; 32];
        v.copy_from_slice(&self.0.clone().hotovo());
        v
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Vyberie z textu kontrolný súčet SHA-256 (64 šestnástkových znakov), napr. z riadku súboru
/// SHA256SUMS („súčet  meno.iso“) alebo zo skopírovaného textu so stránky distribúcie.
pub fn najdi_sucet(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_hexdigit()).find(|s| s.len() == 64).map(|s| s.to_ascii_lowercase())
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn podla_normy() {
        assert_eq!(
            hex(&Sha256::novy().dokonci()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&Sha256::novy().pridaj(b"abc").dokonci()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let m = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(
            hex(&Sha256::novy().pridaj(m).dokonci()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // po kúskoch rovnako ako naraz
        let data: Vec<u8> = (0..10_000u32).map(|i| (i * 7 + 3) as u8).collect();
        let mut s = Sha256::novy();
        for k in data.chunks(37) {
            s.pridaj(k);
        }
        assert_eq!(s.dokonci(), Sha256::novy().pridaj(&data).dokonci());
        let milion = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&Sha256::novy().pridaj(&milion).dokonci()),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn sucet_z_textu() {
        let t = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *ubuntu.iso";
        assert_eq!(najdi_sucet(t).unwrap().len(), 64);
        assert_eq!(najdi_sucet("SHA256 (x.iso) = ABC"), None);
    }
}
