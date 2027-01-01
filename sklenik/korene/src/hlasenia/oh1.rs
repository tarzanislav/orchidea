//! **Staré hlásenia OH1** (H360, do 31. 12. 2026) – **len čítanie** na počítači vlastníka, aby sa dali otvoriť skôr
//! prijaté správy. Krabička posiela len OH2 ([`super::oh2`]); zostavenie správy OH1 je iba v skúškach.
//!
//! Tvar: `OH1 <pseudonym> <base64(R ‖ šifra ‖ značka)>` – ECIES podľa SEC 1 v2 5.1: ECDH P-256 (SP 800-56A 5.7.1.2),
//! HKDF-SHA-256 (RFC 5869) so soľou `R ‖ Q` a info [`INFO`], AES-256-GCM s pridanými údajmi `OH1 <pseudonym>`.

use super::{NAJVIAC_SPRAVA_B, PRIECINOK_KLUCOV, hex, je_pseudonym, z_hex};
use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_kryptografia::{hkdf, p256};
use orchidea_pomocky::base64::dekoduj as z_base64;
use std::path::{Path, PathBuf};

/// Verejný kľúč starých hlásení (`04 ‖ X ‖ Y`) – počítač ním overí, že má správny tajný kľúč.
pub const VEREJNY_KLUC: &str = "0410eb40a44e42ca0656cd2050c3609efb30d7ae92afc6c28a6256f1dd121483e5\
                                d6a659824feca7067870d21fbc270a3271ed37688d97e95b7bb9aba05c121114";
/// Info HKDF.
const INFO: &[u8] = b"ORCHIDEA hlasenia v1 aes-256-gcm";
/// Predpona správy.
const PREDPONA: &str = "OH1";
/// Meno súboru s tajným kľúčom starých hlásení na PC vlastníka.
const SUBOR_TAJNEHO: &str = "hlasenia-tajny.txt";

/// Prečo sa stará správa nedala prečítať.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChybaDesifrovania {
    /// nemá tvar `OH1 <pseudonym> <base64>`
    Tvar,
    /// bod R nie je na krivke
    Bod,
    /// značka nesedí – zlý kľúč alebo zmenená správa
    Znacka,
}

/// Pridané údaje AES-GCM.
fn aad(pseudonym: &str) -> Vec<u8> {
    format!("{PREDPONA} {pseudonym}").into_bytes()
}

/// HKDF-SHA-256: soľ = R ‖ Q, ikm = Z, info = [`INFO`] → (kľúč AES-256, nonce GCM).
fn kluc_a_nonce(spolocne: &[u8; 32], docasny: &[u8], prijemca: &[u8]) -> ([u8; 32], [u8; 12]) {
    let mut sol = Vec::with_capacity(docasny.len() + prijemca.len());
    sol.extend_from_slice(docasny);
    sol.extend_from_slice(prijemca);
    let prk = hkdf::extrahuj::<Sha256>(&sol, spolocne);
    let okm = hkdf::rozsir::<Sha256>(&prk, INFO, 44);
    let mut k = [0u8; 32];
    let mut n = [0u8; 12];
    k.copy_from_slice(&okm[..32]);
    n.copy_from_slice(&okm[32..]);
    (k, n)
}

/// Rozdelí starú správu na (pseudonym, telo base64) – bez dešifrovania.
pub fn tvar(sprava: &str) -> Option<(&str, &str)> {
    let mut c = sprava.trim().splitn(3, ' ');
    let (pred, pseudonym, telo) = (c.next()?, c.next()?, c.next()?);
    (pred == PREDPONA
        && je_pseudonym(pseudonym)
        && telo.len() >= 112
        && telo.len() <= NAJVIAC_SPRAVA_B
        && telo.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')))
    .then_some((pseudonym, telo))
}

/// Prečíta starú správu tajným kľúčom hlásení (PC vlastníka); vráti (pseudonym, text).
pub fn desifruj(tajny: &[u8; 32], sprava: &str) -> Result<(String, String), ChybaDesifrovania> {
    let (pseudonym, telo) = tvar(sprava).ok_or(ChybaDesifrovania::Tvar)?;
    let d = z_base64(telo).ok_or(ChybaDesifrovania::Tvar)?;
    if d.len() < 65 + 16 {
        return Err(ChybaDesifrovania::Tvar);
    }
    let (rr, zvysok) = d.split_at(65);
    let (sifra, znacka) = zvysok.split_at(zvysok.len() - 16);
    let z = p256::spolocne_tajomstvo(tajny, rr).ok_or(ChybaDesifrovania::Bod)?;
    let q = p256::verejny_kluc(tajny);
    let (k, n) = kluc_a_nonce(&z, rr, &q);
    let gcm = AesGcm::novy(&k).ok_or(ChybaDesifrovania::Znacka)?;
    let mut t = sifra.to_vec();
    gcm.desifruj(&n, &aad(pseudonym), &mut t, znacka).map_err(|_| ChybaDesifrovania::Znacka)?;
    Ok((pseudonym.to_string(), String::from_utf8_lossy(&t).into_owned()))
}

/// Tajný kľúč starých hlásení zo súboru (riadky `tajny=` a `verejny=`); overí, že k sebe patria.
pub fn tajny_z_textu(t: &str) -> Result<[u8; 32], String> {
    let pole = |k: &str| t.lines().find_map(|r| r.trim().strip_prefix(k)?.strip_prefix('=').map(str::trim));
    let tajny: [u8; 32] = pole("tajny")
        .and_then(z_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or("súbor nemá riadok tajny= (64 šestnástkových znakov)")?;
    let verejny = verejny_k(&tajny);
    if pole("verejny").is_some_and(|v| !v.eq_ignore_ascii_case(&verejny)) {
        return Err("tajný a verejný kľúč v súbore k sebe nepatria".into());
    }
    Ok(tajny)
}

/// Verejný kľúč k tajnému (šestnástkovo).
pub fn verejny_k(tajny: &[u8; 32]) -> String {
    hex(&p256::verejny_kluc(tajny))
}

/// Cesta k tajnému kľúču starých hlásení na PC: `<rodič priečinka meraní>/KLUCE/hlasenia-tajny.txt`.
pub fn cesta_tajneho(koren: &Path) -> Option<PathBuf> {
    koren.parent().map(|p| p.join(PRIECINOK_KLUCOV).join(SUBOR_TAJNEHO))
}

/// Zostavenie starej správy – **len pre skúšky** čítania (krabička ho nemá).
#[cfg(test)]
pub(super) mod zostavenie {
    use super::*;

    pub fn par(i: u8) -> ([u8; 32], String) {
        let t = p256::tajny_kluc(&[i.wrapping_mul(53).wrapping_add(7); 40]);
        (t, verejny_k(&t))
    }

    pub fn nahoda(i: u8) -> [u8; 40] {
        std::array::from_fn(|j| (j as u8).wrapping_mul(31).wrapping_add(i))
    }

    pub fn zasifruj(prijemca_hex: &str, pseudonym: &str, text: &[u8], nahoda: &[u8; 40]) -> String {
        let q = z_hex(prijemca_hex).unwrap();
        let r = p256::tajny_kluc(nahoda);
        let rr = p256::verejny_kluc(&r);
        let (k, n) = kluc_a_nonce(&p256::spolocne_tajomstvo(&r, &q).unwrap(), &rr, &q);
        let mut sifra = text.to_vec();
        let znacka = AesGcm::novy(&k).unwrap().zasifruj(&n, &aad(pseudonym), &mut sifra);
        let telo = [&rr[..], &sifra, &znacka].concat();
        format!("{PREDPONA} {pseudonym} {}", orchidea_pomocky::base64::zakoduj(&telo))
    }
}

#[cfg(test)]
mod skusky {
    use super::zostavenie::{nahoda, par, zasifruj};
    use super::*;
    use orchidea_pomocky::base64::zakoduj as base64;

    /// **H360/H499:** staré hlásenia sa stále prečítajú; zlý kľúč, zmenená správa a vymenený pseudonym → chyba.
    #[test]
    fn h360_citanie_starych() {
        let (t, v) = par(1);
        let text = "hlasenie=1\ndruh=suhrn\nteplota_max=71.5\nčas=ľščťž\n";
        let s = zasifruj(&v, "0123456789abcdef", text.as_bytes(), &nahoda(1));
        assert_eq!(desifruj(&t, &s).unwrap(), ("0123456789abcdef".to_string(), text.to_string()));
        assert_eq!(desifruj(&par(2).0, &s), Err(ChybaDesifrovania::Znacka));
        let (_, telo) = tvar(&s).unwrap();
        let zmenena = |i: usize, x: u8| {
            let mut b = z_base64(telo).unwrap();
            b[i] ^= x;
            format!("OH1 0123456789abcdef {}", base64(&b))
        };
        assert_eq!(desifruj(&t, &zmenena(70, 1)), Err(ChybaDesifrovania::Znacka));
        assert!(desifruj(&t, &zmenena(10, 0x40)).is_err(), "zlý bod R");
        let iny = s.replace("OH1 0123456789abcdef", "OH1 fedcba9876543210");
        assert_eq!(desifruj(&t, &iny), Err(ChybaDesifrovania::Znacka));
        for z in ["", "ahoj", "OH1 0123456789abcdef", "OH2 0123456789abcdef AAAA", "OH1 0123 AAAA"] {
            assert_eq!(desifruj(&t, z), Err(ChybaDesifrovania::Tvar), "{z}");
        }
        // súbor s tajným kľúčom
        let subor = |v: &str| format!("# poznámka\ntajny={}\nverejny={v}\n", hex(&t));
        assert_eq!(tajny_z_textu(&subor(&v)).unwrap(), t);
        assert!(tajny_z_textu(&subor(&par(3).1)).is_err());
        assert!(tajny_z_textu("").is_err());
    }

    /// **H360:** tajný kľúč vlastníka patrí k verejnému kľúču v kóde – len keď je nastavená premenná
    /// `ORCHIDEA_H360_TAJNY` (cesta k `hlasenia-tajny.txt` na PC vlastníka), inak nič.
    #[test]
    fn h360_tajny_kluc_vlastnika() {
        let Some(c) = std::env::var_os("ORCHIDEA_H360_TAJNY") else { return };
        let t = tajny_z_textu(&std::fs::read_to_string(c).unwrap()).unwrap();
        assert_eq!(verejny_k(&t), VEREJNY_KLUC);
        let s = zasifruj(VEREJNY_KLUC, "0123456789abcdef", b"skuska", &nahoda(9));
        assert_eq!(desifruj(&t, &s).unwrap().1, "skuska");
    }
}
