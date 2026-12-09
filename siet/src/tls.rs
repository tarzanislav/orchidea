//! Klient TLS 1.3 – šifrované spojenie s webom (HTTPS), úloha A12; TLS 1.2 ako pokračovanie tej istej výmeny
//! (modul `tls12`, H2) pre servery, ktoré TLS 1.3 nevedia.
//!
//! Podľa **RFC 8446**: záznamová vrstva (5, ochrana záznamu 5.2, nonce 5.3), výmena (4: ClientHello 4.1.2,
//! ServerHello 4.1.3, HelloRetryRequest 4.1.4, rozšírenia 4.2, cookie 4.2.2, EncryptedExtensions 4.3.1, Certificate
//! 4.4.2, CertificateVerify 4.4.3, Finished 4.4.4, KeyUpdate 4.6.3), prepis po HelloRetryRequest (4.4.1), odvodenie
//! kľúčov (7.1), kľúče prenosu (7.3), upozornenia (6). Režim kompatibility so sprostredkovateľmi (D.4): neprázdne
//! legacy_session_id a jediný ChangeCipherSpec pred druhým letom (po HelloRetryRequest pred druhým ClientHello).
//!
//! Šifrovacie sady TLS_AES_128_GCM_SHA256, TLS_AES_256_GCM_SHA384 a TLS_CHACHA20_POLY1305_SHA256 v **poradí podľa
//! hardvéru** (H123, [`ponuka`]): keď AES-GCM počítajú inštrukcie procesora (ARMv8 Crypto AES + PMULL – X96 S905X3,
//! Odroid C4, RPi 5; AES-NI + PCLMULQDQ na PC), idú prvé AES-128-GCM a AES-256-GCM; bez nich (RPi 3 BCM2837,
//! RPi 4/400 BCM2711, 32-bitové ciele) prvá ChaCha20-Poly1305 – v softvéri je rýchlejšia. Klient sady len ponúka,
//! vyberá server (RFC 8446 4.1.1); poradie klienta rešpektuje napr. OpenSSL bez SSL_OP_CIPHER_SERVER_PREFERENCE
//! (overené skúškou proti `openssl s_server`) a Go crypto/tls volí AES-GCM, len keď ho klient uvedie prvé a server
//! má inštrukcie AES. Dohoda o kľúči X25519 (RFC 7748, KORENE), secp256r1 (P-256,
//! povinná podľa 9.1) a secp384r1 (P-384). Prvý ClientHello nesie podiel kľúča len pre X25519; kľúč P-256 alebo
//! P-384 sa počíta až vtedy, keď ho server vyžiada správou HelloRetryRequest (4.1.4) – chladný systém nerobí
//! zbytočnú prácu. Ponuka secp384r1 je potrebná aj pre TLS 1.2: supported_groups tam obmedzuje aj krivku
//! certifikátu ECDSA servera (RFC 8422 5.1) – bez nej by servery s certifikátom P-384 zlyhali.
//!
//! Overenie certifikátov a podpisu servera robí [`Overovac`] (krok 4 – X.509, ECDSA, RSA). Bez neho sa spojenie
//! nenadviaže – **neexistuje režim „bez overenia“** mimo skúšok.
//!
//! **TLS 1.2** (RFC 5246): ten istý ClientHello ponúka obe verzie (supported_versions 1.3, 1.2 – žiadny nový pokus
//! so slabšou ponukou). Keď server zvolí TLS 1.2, klient najprv skontroluje ochranu proti zníženiu verzie
//! (RFC 8446 4.1.3) a výmenu dokončí modul `tls12`: len ECDHE (X25519, secp256r1, secp384r1 – dopredná
//! bezpečnosť) a AEAD – ChaCha20-Poly1305 (RFC 7905), AES-GCM (RFC 5288, RFC 5289), v tom istom poradí podľa
//! hardvéru. Po výmene je to ten istý typ [`Tls`].

#[path = "tls12.rs"]
mod tls12;

use std::io::{self, Read, Write};

use orchidea_kryptografia::aes::{AesGcm, Cesta};
use orchidea_kryptografia::hkdf;
use orchidea_kryptografia::hmac::Hmac;
use orchidea_kryptografia::sha2::{Sha256, Sha384};
use orchidea_kryptografia::{Odtlacok, rovnake};
use orchidea_kryptografia::{p256, p384};

/// Najväčší obsah záznamu (2¹⁴) a šifrový text (2¹⁴ + 256) – RFC 8446 5.1, 5.2.
const NAJVIAC_OBSAH: usize = 1 << 14;
const NAJVIAC_SIFRA: usize = NAJVIAC_OBSAH + 256;
/// Najväčšia správa výmeny, ktorú klient prijme (reťaz certifikátov).
const NAJVIAC_SPRAVA: usize = 64 * 1024;

const ZAZNAM_CCS: u8 = 20;
const ZAZNAM_UPOZORNENIE: u8 = 21;
const ZAZNAM_VYMENA: u8 = 22;
const ZAZNAM_DATA: u8 = 23;

const CLIENT_HELLO: u8 = 1;
const SERVER_HELLO: u8 = 2;
const NEW_SESSION_TICKET: u8 = 4;
const ENCRYPTED_EXTENSIONS: u8 = 8;
const CERTIFICATE: u8 = 11;
const CERTIFICATE_REQUEST: u8 = 13;
const CERTIFICATE_VERIFY: u8 = 15;
const FINISHED: u8 = 20;
const KEY_UPDATE: u8 = 24;

const ROZ_SERVER_NAME: u16 = 0;
const ROZ_SUPPORTED_GROUPS: u16 = 10;
const ROZ_SIGNATURE_ALGORITHMS: u16 = 13;
const ROZ_ALPN: u16 = 16;
const ROZ_SUPPORTED_VERSIONS: u16 = 43;
const ROZ_COOKIE: u16 = 44;
const ROZ_KEY_SHARE: u16 = 51;

const SKUPINA_X25519: u16 = 0x001d;
const SKUPINA_SECP256R1: u16 = 0x0017;
const SKUPINA_SECP384R1: u16 = 0x0018;
/// Ponuka skupín v supported_groups (RFC 8446 4.2.7, v TLS 1.2 aj krivky certifikátu ECDSA – RFC 8422 5.1); podiel
/// kľúča v prvom ClientHello len pre X25519.
const SKUPINY: [u16; 3] = [SKUPINA_X25519, SKUPINA_SECP256R1, SKUPINA_SECP384R1];
/// Náhoda na tajný kľúč krivky NIST, keď ju server zvolí (FIPS 186-5 A.2.1: len(n) + 64 bitov) – secp256r1 40 B,
/// secp384r1 56 B; tu najväčšia z nich.
const NAHODA_NIST: usize = 56;
/// Najviac bajtov náhody z jadra na jedno nadviazanie [`nadviaz`]: 3 × 32 B (tajný kľúč X25519, náhodná hodnota
/// ClientHello, legacy_session_id) a najviac jeden tajný kľúč krivky NIST ([`NAHODA_NIST`]) – v TLS 1.3 po
/// HelloRetryRequest, alebo v TLS 1.2 po ServerKeyExchange; obe cesty sa vylučujú (TLS 1.2 po HelloRetryRequest
/// sa odmietne).
pub const NAHODA_NAJVIAC: usize = 96 + NAHODA_NIST;
const TLS13: u16 = 0x0304;
/// Syntetická správa message_hash, ktorá v prepise nahradí prvý ClientHello po HelloRetryRequest (RFC 8446 4.4.1).
const MESSAGE_HASH: u8 = 254;

/// Upozornenia (RFC 8446 6.2), ktoré klient pošle, keď zruší výmenu ešte pred kľúčmi výmeny.
const UPOZ_UNEXPECTED_MESSAGE: u8 = 10;
const UPOZ_ILLEGAL_PARAMETER: u8 = 47;
const UPOZ_DECODE_ERROR: u8 = 50;
const UPOZ_UNSUPPORTED_EXTENSION: u8 = 110;

/// Náhodná hodnota ServerHello, ktorá znamená HelloRetryRequest (SHA-256 z „HelloRetryRequest“, RFC 8446 4.1.3).
const HRR: [u8; 32] = [
    0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8, 0x91, 0xc2,
    0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8, 0x33, 0x9c,
];

/// Podpisové schémy, ktoré klient prijme (RFC 8446 4.2.3): ECDSA, RSA-PSS (rsae), v certifikátoch aj PKCS #1 v1.5.
pub const PODPISY: [u16; 8] = [0x0403, 0x0503, 0x0804, 0x0805, 0x0806, 0x0401, 0x0501, 0x0601];

/// Chyba spojenia TLS.
#[derive(Debug)]
pub enum Chyba {
    Spojenie(io::Error),
    /// server porušil protokol (správa, dĺžka, poradie)
    Protokol(&'static str),
    /// server nepodporuje nič z ponuky (verzia, sada, skupina)
    Nezhoda(&'static str),
    /// overenie certifikátu alebo podpisu zlyhalo
    Overenie(String),
    /// Finished nesedí – niekto upravil výmenu
    ZlaVymena,
    /// server poslal upozornenie (kód podľa RFC 8446 6, RFC 5246 7.2)
    Upozornenie(u8),
    /// AEAD: zlá značka záznamu
    ZlyZaznam,
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Chyba::Spojenie(e) => write!(f, "spojenie: {e}"),
            Chyba::Protokol(c) => write!(f, "server porušil protokol TLS ({c})"),
            Chyba::Nezhoda(c) => write!(f, "server nepodporuje {c}"),
            Chyba::Overenie(c) => write!(f, "server sa neoveril: {c}"),
            Chyba::ZlaVymena => write!(f, "výmena kľúčov bola zmenená (Finished nesedí)"),
            Chyba::Upozornenie(k) => write!(f, "server ukončil spojenie (upozornenie TLS {k})"),
            Chyba::ZlyZaznam => write!(f, "zašifrovaný záznam je poškodený"),
        }
    }
}

impl std::error::Error for Chyba {}

impl From<io::Error> for Chyba {
    fn from(e: io::Error) -> Chyba {
        Chyba::Spojenie(e)
    }
}

impl From<Chyba> for io::Error {
    fn from(e: Chyba) -> io::Error {
        match e {
            Chyba::Spojenie(e) => e,
            iny => io::Error::new(io::ErrorKind::InvalidData, iny.to_string()),
        }
    }
}

/// Verejný kľúč servera z certifikátu (vráti [`Overovac::over_retaz`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerejnyKluc {
    /// OID algoritmu (napr. „1.2.840.10045.2.1“ pre EC, „1.2.840.113549.1.1.1“ pre RSA) a parametre
    pub algoritmus: Vec<u8>,
    pub parametre: Vec<u8>,
    /// subjectPublicKey (bez bitu nevyužitých bitov)
    pub kluc: Vec<u8>,
}

/// Overenie servera: reťaz certifikátov pre meno a podpis CertificateVerify.
pub trait Overovac {
    /// `retaz[0]` = certifikát servera (DER), ďalej sprostredkujúce; vráti verejný kľúč servera.
    fn over_retaz(&self, retaz: &[Vec<u8>], meno: &str) -> Result<VerejnyKluc, String>;
    /// Podpis `podpis` schémou `schema` (RFC 8446 4.2.3) nad `sprava` kľúčom `kluc`.
    fn over_podpis(
        &self,
        kluc: &VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String>;

    /// Podpis ServerKeyExchange v TLS 1.2 (RFC 5246 7.4.1.4.1, 7.4.3; RFC 8422 5.4) schémou `schema` z ponuky
    /// klienta: ECDSA (odtlačok nie je viazaný na krivku), RSA-PSS (rsae) a aj RSA PKCS #1 v1.5. Predvolene len
    /// schémy, ktoré [`Overovac::over_podpis`] overí v TLS 1.3 (to je prísnejšia podmnožina); PKCS #1 v1.5 musí
    /// overovač doplniť sám.
    fn over_podpis_tls12(
        &self,
        kluc: &VerejnyKluc,
        schema: u16,
        sprava: &[u8],
        podpis: &[u8],
    ) -> Result<(), String> {
        match schema {
            0x0403 | 0x0503 | 0x0804..=0x0806 => self.over_podpis(kluc, schema, sprava, podpis),
            _ => Err(format!("podpisová schéma 0x{schema:04x} v TLS 1.2 – overovač ju nepozná")),
        }
    }
}

/// Odtlačok sady (SHA-256 alebo SHA-384).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hash {
    S256,
    S384,
}

impl Hash {
    fn dlzka(self) -> usize {
        match self {
            Hash::S256 => 32,
            Hash::S384 => 48,
        }
    }
    fn z(self, d: &[u8]) -> Vec<u8> {
        match self {
            Hash::S256 => Sha256::z(d),
            Hash::S384 => Sha384::z(d),
        }
    }
    fn hmac(self, k: &[u8], d: &[u8]) -> Vec<u8> {
        match self {
            Hash::S256 => Hmac::<Sha256>::z(k, d),
            Hash::S384 => Hmac::<Sha384>::z(k, d),
        }
    }
    fn extrahuj(self, sol: &[u8], ikm: &[u8]) -> Vec<u8> {
        match self {
            Hash::S256 => hkdf::extrahuj::<Sha256>(sol, ikm),
            Hash::S384 => hkdf::extrahuj::<Sha384>(sol, ikm),
        }
    }
    fn menovka(self, tajomstvo: &[u8], menovka: &str, kontext: &[u8], dlzka: usize) -> Vec<u8> {
        match self {
            Hash::S256 => hkdf::rozsir_menovku::<Sha256>(tajomstvo, menovka, kontext, dlzka),
            Hash::S384 => hkdf::rozsir_menovku::<Sha384>(tajomstvo, menovka, kontext, dlzka),
        }
    }
    /// Derive-Secret (RFC 8446 7.1) s hotovým odtlačkom prepisu.
    fn odvod(self, tajomstvo: &[u8], menovka: &str, prepis: &[u8]) -> Vec<u8> {
        self.menovka(tajomstvo, menovka, prepis, self.dlzka())
    }
}

/// Prepis výmeny (transcript) – odtlačok všetkých správ výmeny v poradí.
#[derive(Debug, Clone)]
enum Prepis {
    S256(Sha256),
    S384(Sha384),
}

impl Prepis {
    fn novy(h: Hash) -> Prepis {
        match h {
            Hash::S256 => Prepis::S256(Sha256::novy()),
            Hash::S384 => Prepis::S384(Sha384::novy()),
        }
    }
    fn pridaj(&mut self, d: &[u8]) {
        match self {
            Prepis::S256(x) => x.pridaj(d),
            Prepis::S384(x) => x.pridaj(d),
        }
    }
    fn odtlacok(&self) -> Vec<u8> {
        match self {
            Prepis::S256(x) => x.clone().hotovo(),
            Prepis::S384(x) => x.clone().hotovo(),
        }
    }
}

/// Šifrovacia sada TLS 1.3 (RFC 8446 B.4) alebo TLS 1.2 – len ECDHE s AEAD (RFC 7905, RFC 5289).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sada {
    Aes128Gcm = 0x1301,
    Aes256Gcm = 0x1302,
    Chacha20Poly1305 = 0x1303,
    /// TLS 1.2: TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256 (RFC 7905)
    EcdsaChacha20Poly1305 = 0xcca9,
    /// TLS 1.2: TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256 (RFC 7905)
    RsaChacha20Poly1305 = 0xcca8,
    /// TLS 1.2: TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256 (RFC 5289)
    EcdsaAes128Gcm = 0xc02b,
    /// TLS 1.2: TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256 (RFC 5289)
    RsaAes128Gcm = 0xc02f,
    /// TLS 1.2: TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384 (RFC 5289)
    EcdsaAes256Gcm = 0xc02c,
    /// TLS 1.2: TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384 (RFC 5289)
    RsaAes256Gcm = 0xc030,
}

impl Sada {
    fn z(c: u16) -> Option<Sada> {
        match c {
            0x1301 => Some(Sada::Aes128Gcm),
            0x1302 => Some(Sada::Aes256Gcm),
            0x1303 => Some(Sada::Chacha20Poly1305),
            _ => None,
        }
    }
    /// Odtlačok sady – v TLS 1.2 aj odtlačok PRF (RFC 5246 5, RFC 5289 3.2).
    fn hash(self) -> Hash {
        match self {
            Sada::Aes256Gcm | Sada::EcdsaAes256Gcm | Sada::RsaAes256Gcm => Hash::S384,
            _ => Hash::S256,
        }
    }
    fn dlzka_kluca(self) -> usize {
        match self {
            Sada::Aes128Gcm | Sada::EcdsaAes128Gcm | Sada::RsaAes128Gcm => 16,
            _ => 32,
        }
    }
    /// Meno sady pre záznamy.
    pub fn meno(self) -> &'static str {
        match self {
            Sada::Aes128Gcm => "TLS_AES_128_GCM_SHA256",
            Sada::Aes256Gcm => "TLS_AES_256_GCM_SHA384",
            Sada::Chacha20Poly1305 => "TLS_CHACHA20_POLY1305_SHA256",
            Sada::EcdsaChacha20Poly1305 => "TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256",
            Sada::RsaChacha20Poly1305 => "TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256",
            Sada::EcdsaAes128Gcm => "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
            Sada::RsaAes128Gcm => "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
            Sada::EcdsaAes256Gcm => "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
            Sada::RsaAes256Gcm => "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
        }
    }
    /// H56: sada so šifrou ChaCha20-Poly1305 (inak AES-GCM) – do počítadiel zvolených sád.
    pub fn je_chacha(self) -> bool {
        matches!(self, Sada::Chacha20Poly1305 | Sada::EcdsaChacha20Poly1305 | Sada::RsaChacha20Poly1305)
    }
    /// Sada dohodnutá v TLS 1.2 (nie TLS 1.3).
    pub fn je_tls12(self) -> bool {
        (self as u16) >> 8 != 0x13
    }
}

/// Sady TLS 1.3 v poradí ponuky **bez** inštrukcií AES (H123): ChaCha20-Poly1305 prvá – v softvéri je asi 4×
/// rýchlejšia ako AES-GCM v konštantnom čase (bitové rezy; meranie `tests/meranie_sifier.rs`, PC 9. 12.).
const PONUKA_SOFT: [Sada; 3] = [Sada::Chacha20Poly1305, Sada::Aes128Gcm, Sada::Aes256Gcm];
/// Sady TLS 1.3 v poradí ponuky **s** inštrukciami AES a polynomického násobenia (H123): AES-128-GCM, AES-256-GCM,
/// až potom ChaCha20-Poly1305 – AES-GCM v hardvéri je asi 3× lacnejšie ako ChaCha20-Poly1305 v softvéri (PC 9. 12.
/// 1 MB dešifrovania: 1,2 ms proti 4,1 ms).
const PONUKA_HW: [Sada; 3] = [Sada::Aes128Gcm, Sada::Aes256Gcm, Sada::Chacha20Poly1305];

/// H123: počíta AES-GCM tento procesor inštrukciami (AES aj PMULL, resp. AES-NI aj PCLMULQDQ)? Zistené za behu raz
/// za proces ([`Cesta::zistena`]) – to isté ako `aes_hw` v riadku denníka `FILM_SIET`.
pub fn aes_v_hardveri() -> bool {
    Cesta::zistena().hardver()
}

/// H123: sady TLS 1.3 v poradí ponuky podľa hardvéru – s inštrukciami AES najprv AES-GCM, bez nich ChaCha20-Poly1305
/// (sady TLS 1.2 za nimi v tom istom duchu: `tls12::ponuka`). Množina sád je v oboch poradiach rovnaká.
pub fn ponuka(aes_hw: bool) -> [Sada; 3] {
    if aes_hw { PONUKA_HW } else { PONUKA_SOFT }
}

#[derive(Clone)]
enum Sifra {
    Aes(AesGcm),
    Chacha([u8; 32]),
}

/// Kľúče jedného smeru: šifra, IV a poradové číslo záznamu (RFC 8446 5.3).
#[derive(Clone)]
struct Smer {
    sada: Sada,
    tajomstvo: Vec<u8>,
    sifra: Sifra,
    iv: [u8; 12],
    poradie: u64,
}

impl std::fmt::Debug for Smer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Smer({}, záznam {}, kľúč skrytý)", self.sada.meno(), self.poradie)
    }
}

impl Smer {
    /// Kľúče prenosu z tajomstva (RFC 8446 7.3).
    fn z_tajomstva(sada: Sada, tajomstvo: Vec<u8>) -> Smer {
        let h = sada.hash();
        let kluc = h.menovka(&tajomstvo, "key", &[], sada.dlzka_kluca());
        let iv: [u8; 12] = h.menovka(&tajomstvo, "iv", &[], 12).try_into().unwrap_or([0; 12]);
        let sifra = match sada {
            Sada::Chacha20Poly1305 => Sifra::Chacha(kluc.as_slice().try_into().unwrap_or([0; 32])),
            _ => Sifra::Aes(AesGcm::novy(&kluc).unwrap_or_else(unreachable_aes)),
        };
        Smer { sada, tajomstvo, sifra, iv, poradie: 0 }
    }

    /// KeyUpdate: nové tajomstvo „traffic upd“ (RFC 8446 7.2).
    fn aktualizuj(&mut self) {
        let h = self.sada.hash();
        let nove = h.menovka(&self.tajomstvo, "traffic upd", &[], h.dlzka());
        *self = Smer::z_tajomstva(self.sada, nove);
    }

    fn nonce(&self) -> [u8; 12] {
        let mut n = self.iv;
        for (x, b) in n[4..].iter_mut().zip(self.poradie.to_be_bytes()) {
            *x ^= b;
        }
        n
    }

    /// Zašifruje vnútorný obsah (obsah ‖ typ) do celého záznamu.
    fn zasifruj(&mut self, typ: u8, obsah: &[u8]) -> Vec<u8> {
        if self.sada.je_tls12() {
            return tls12::zasifruj(self, typ, obsah);
        }
        let mut vnutro = Vec::with_capacity(obsah.len() + 17);
        vnutro.extend_from_slice(obsah);
        vnutro.push(typ);
        let dlzka = vnutro.len() + 16;
        let hlavicka = [ZAZNAM_DATA, 3, 3, (dlzka >> 8) as u8, dlzka as u8];
        let nonce = self.nonce();
        let znacka = match &self.sifra {
            Sifra::Aes(g) => g.zasifruj(&nonce, &hlavicka, &mut vnutro),
            Sifra::Chacha(k) => sklenik_korene::zasifruj(k, &nonce, &hlavicka, &mut vnutro),
        };
        self.poradie += 1;
        let mut z = hlavicka.to_vec();
        z.extend_from_slice(&vnutro);
        z.extend_from_slice(&znacka);
        z
    }

    /// Dešifruje telo záznamu; vráti (skutočný typ, obsah) – nulová výplň sa odstráni (RFC 8446 5.4).
    fn desifruj(&mut self, hlavicka: &[u8; 5], telo: &[u8]) -> Result<(u8, Vec<u8>), Chyba> {
        if self.sada.je_tls12() {
            return tls12::desifruj(self, hlavicka, telo);
        }
        if telo.len() < 17 {
            return Err(Chyba::Protokol("príliš krátky zašifrovaný záznam"));
        }
        let (data, znacka) = telo.split_at(telo.len() - 16);
        let mut d = data.to_vec();
        let nonce = self.nonce();
        let ok = match &self.sifra {
            Sifra::Aes(g) => g.desifruj(&nonce, hlavicka, &mut d, znacka).is_ok(),
            Sifra::Chacha(k) => {
                let z: [u8; 16] = znacka.try_into().map_err(|_| Chyba::ZlyZaznam)?;
                sklenik_korene::desifruj(k, &nonce, hlavicka, &mut d, &z).is_ok()
            }
        };
        if !ok {
            return Err(Chyba::ZlyZaznam);
        }
        self.poradie += 1;
        while d.last() == Some(&0) {
            d.pop();
        }
        let typ = d.pop().ok_or(Chyba::Protokol("záznam bez typu"))?;
        Ok((typ, d))
    }
}

fn unreachable_aes() -> AesGcm {
    // dĺžka kľúča je daná sadou (16 alebo 32 B) – AesGcm::novy nezlyhá
    AesGcm::novy(&[0; 16]).unwrap_or_else(|| unreachable!("AES-128 kľúč 16 B"))
}

// ---- pomocné kódovanie (RFC 8446 3: vektory s dĺžkou 1, 2 alebo 3 B) ----

fn s_dlzkou2(v: &mut Vec<u8>, data: &[u8]) {
    v.extend_from_slice(&(data.len() as u16).to_be_bytes());
    v.extend_from_slice(data);
}

fn rozsirenie(v: &mut Vec<u8>, typ: u16, data: &[u8]) {
    v.extend_from_slice(&typ.to_be_bytes());
    s_dlzkou2(v, data);
}

fn sprava_vymeny(typ: u8, telo: &[u8]) -> Vec<u8> {
    let mut v = vec![typ, (telo.len() >> 16) as u8, (telo.len() >> 8) as u8, telo.len() as u8];
    v.extend_from_slice(telo);
    v
}

/// Čítačka bajtov s kontrolou presahu.
struct Citac<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Citac<'a> {
    fn novy(d: &'a [u8]) -> Citac<'a> {
        Citac { d, i: 0 }
    }
    fn bajty(&mut self, n: usize) -> Result<&'a [u8], Chyba> {
        let b = self.d.get(self.i..self.i + n).ok_or(Chyba::Protokol("správa skrátená"))?;
        self.i += n;
        Ok(b)
    }
    fn u8(&mut self) -> Result<u8, Chyba> {
        Ok(self.bajty(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, Chyba> {
        let b = self.bajty(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u24(&mut self) -> Result<usize, Chyba> {
        let b = self.bajty(3)?;
        Ok(((b[0] as usize) << 16) | ((b[1] as usize) << 8) | b[2] as usize)
    }
    fn vektor1(&mut self) -> Result<&'a [u8], Chyba> {
        let n = self.u8()? as usize;
        self.bajty(n)
    }
    fn vektor2(&mut self) -> Result<&'a [u8], Chyba> {
        let n = self.u16()? as usize;
        self.bajty(n)
    }
    fn vektor3(&mut self) -> Result<&'a [u8], Chyba> {
        let n = self.u24()?;
        self.bajty(n)
    }
    fn koniec(&self) -> bool {
        self.i == self.d.len()
    }
}

/// ClientHello (RFC 8446 4.1.2) – `nahodne` = 32 B náhody, `relacia` = 32 B legacy_session_id (D.4),
/// `verejny` = kľúč X25519. SNI len pre meno (nie číselnú adresu – RFC 6066 3). Ponúka aj TLS 1.2 (sady
/// a rozšírenia z modulu `tls12`); poradie sád podľa hardvéru tohto procesora ([`ponuka`], [`aes_v_hardveri`]).
pub fn client_hello(meno: &str, nahodne: &[u8; 32], relacia: &[u8; 32], verejny: &[u8; 32]) -> Vec<u8> {
    client_hello_s(meno, nahodne, relacia, SKUPINA_X25519, verejny, None, aes_v_hardveri())
}

/// ClientHello s jedným podielom kľúča (`skupina`, `verejny`) a prípadne s cookie (4.2.2); `aes_hw` určí poradie
/// sád ([`ponuka`]). Druhý ClientHello po HelloRetryRequest je s prvým zhodný okrem key_share a cookie (4.1.2) –
/// oba vznikajú touto funkciou s tým istým `aes_hw`.
fn client_hello_s(
    meno: &str,
    nahodne: &[u8; 32],
    relacia: &[u8; 32],
    skupina: u16,
    verejny: &[u8],
    cookie: Option<&[u8]>,
    aes_hw: bool,
) -> Vec<u8> {
    let mut t = Vec::with_capacity(256);
    t.extend_from_slice(&0x0303u16.to_be_bytes());
    t.extend_from_slice(nahodne);
    t.push(32);
    t.extend_from_slice(relacia);
    // sady TLS 1.3, za nimi TLS 1.2 (len ECDHE s AEAD) – v poradí podľa hardvéru (H123)
    let sady: Vec<u8> =
        ponuka(aes_hw).iter().chain(&tls12::ponuka(aes_hw)).flat_map(|s| (*s as u16).to_be_bytes()).collect();
    s_dlzkou2(&mut t, &sady);
    t.extend_from_slice(&[1, 0]);
    let mut r = Vec::with_capacity(128);
    if meno.parse::<std::net::IpAddr>().is_err() {
        let mut zoznam = vec![0u8];
        s_dlzkou2(&mut zoznam, meno.as_bytes());
        let mut sni = Vec::new();
        s_dlzkou2(&mut sni, &zoznam);
        rozsirenie(&mut r, ROZ_SERVER_NAME, &sni);
    }
    let mut skupiny = Vec::new();
    s_dlzkou2(&mut skupiny, &SKUPINY.iter().flat_map(|s| s.to_be_bytes()).collect::<Vec<u8>>());
    rozsirenie(&mut r, ROZ_SUPPORTED_GROUPS, &skupiny);
    let mut podpisy = Vec::new();
    s_dlzkou2(&mut podpisy, &PODPISY.iter().flat_map(|p| p.to_be_bytes()).collect::<Vec<u8>>());
    rozsirenie(&mut r, ROZ_SIGNATURE_ALGORITHMS, &podpisy);
    let mut alpn = Vec::new();
    let mut protokol = vec![8u8];
    protokol.extend_from_slice(b"http/1.1");
    s_dlzkou2(&mut alpn, &protokol);
    rozsirenie(&mut r, ROZ_ALPN, &alpn);
    rozsirenie(&mut r, ROZ_SUPPORTED_VERSIONS, &[4, 0x03, 0x04, 0x03, 0x03]);
    if let Some(c) = cookie {
        let mut d = Vec::new();
        s_dlzkou2(&mut d, c);
        rozsirenie(&mut r, ROZ_COOKIE, &d);
    }
    let mut podiel = skupina.to_be_bytes().to_vec();
    s_dlzkou2(&mut podiel, verejny);
    let mut podiely = Vec::new();
    s_dlzkou2(&mut podiely, &podiel);
    rozsirenie(&mut r, ROZ_KEY_SHARE, &podiely);
    tls12::rozsirenia(&mut r);
    s_dlzkou2(&mut t, &r);
    sprava_vymeny(CLIENT_HELLO, &t)
}

/// Čo klient potrebuje zo ServerHello.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerHello {
    pub sada: Sada,
    /// skupina podielu kľúča servera (RFC 8446 4.2.8) – tá, pre ktorú klient poslal svoj podiel
    pub skupina: u16,
    /// verejný kľúč servera: X25519 32 B, secp256r1 65 B, secp384r1 97 B (04 ‖ X ‖ Y, tvar sa overí pri výpočte
    /// tajomstva)
    pub verejny: Vec<u8>,
}

/// Rozbor ServerHello (RFC 8446 4.1.3) – telo bez hlavičky správy. `skupina` = skupina podielu kľúča, ktorý klient
/// poslal v (poslednom) ClientHello; server musí odpovedať v tej istej (4.2.8).
fn precitaj_server_hello(telo: &[u8], relacia: &[u8; 32], skupina: u16) -> Result<ServerHello, Chyba> {
    let mut c = Citac::novy(telo);
    if c.u16()? != 0x0303 {
        return Err(Chyba::Protokol("legacy_version"));
    }
    if c.bajty(32)? == HRR {
        return Err(Chyba::Protokol("HelloRetryRequest na mieste ServerHello"));
    }
    if c.vektor1()? != relacia {
        return Err(Chyba::Protokol("legacy_session_id_echo"));
    }
    let sada = Sada::z(c.u16()?).ok_or(Chyba::Protokol("sada mimo ponuky"))?;
    if c.u8()? != 0 {
        return Err(Chyba::Protokol("kompresia"));
    }
    let mut r = Citac::novy(c.vektor2()?);
    let (mut verzia, mut kluc) = (None, None);
    while !r.koniec() {
        let typ = r.u16()?;
        let mut d = Citac::novy(r.vektor2()?);
        match typ {
            ROZ_SUPPORTED_VERSIONS => verzia = Some(d.u16()?),
            ROZ_KEY_SHARE => {
                if d.u16()? != skupina {
                    return Err(Chyba::Protokol("key_share mimo ponuky"));
                }
                let k = d.vektor2()?;
                let dlzka = match skupina {
                    SKUPINA_SECP256R1 => 65,
                    SKUPINA_SECP384R1 => 97,
                    _ => 32,
                };
                if k.len() != dlzka {
                    return Err(Chyba::Protokol("dĺžka kľúča v key_share"));
                }
                kluc = Some(k.to_vec());
            }
            _ => {}
        }
    }
    if verzia != Some(TLS13) {
        return Err(Chyba::Nezhoda("TLS 1.3"));
    }
    Ok(ServerHello { sada, skupina, verejny: kluc.ok_or(Chyba::Protokol("chýba key_share"))? })
}

/// Čo klient potrebuje z HelloRetryRequest (RFC 8446 4.1.4).
#[derive(Debug, Clone, PartialEq, Eq)]
struct HelloRetry {
    sada: Sada,
    /// skupina, pre ktorú server chce podiel kľúča (key_share so selected_group, 4.2.8)
    skupina: Option<u16>,
    /// cookie (4.2.2) – klient ho bez zmeny vráti v druhom ClientHello
    cookie: Option<Vec<u8>>,
}

/// Rozbor HelloRetryRequest (RFC 8446 4.1.4) – telo bez hlavičky správy; `poslana` = skupina podielu kľúča
/// v prvom ClientHello. Chyba nesie kód upozornenia (6.2), s ktorým klient výmenu zruší.
fn precitaj_hrr(telo: &[u8], relacia: &[u8; 32], poslana: u16) -> Result<HelloRetry, (u8, &'static str)> {
    let skratene = |_| (UPOZ_DECODE_ERROR, "HelloRetryRequest: zlé dĺžky");
    let zly = |t| Err((UPOZ_ILLEGAL_PARAMETER, t));
    let mut c = Citac::novy(telo);
    // legacy_version, legacy_session_id_echo, cipher_suite, legacy_compression_method ako v ServerHello (4.1.3)
    if c.u16().map_err(skratene)? != 0x0303 {
        return zly("HelloRetryRequest: legacy_version");
    }
    if c.bajty(32).map_err(skratene)? != HRR {
        return zly("HelloRetryRequest: náhodná hodnota");
    }
    if c.vektor1().map_err(skratene)? != relacia {
        return zly("HelloRetryRequest: legacy_session_id_echo");
    }
    let Some(sada) = Sada::z(c.u16().map_err(skratene)?) else {
        return zly("HelloRetryRequest: sada mimo ponuky");
    };
    if c.u8().map_err(skratene)? != 0 {
        return zly("HelloRetryRequest: kompresia");
    }
    let mut r = Citac::novy(c.vektor2().map_err(skratene)?);
    if !c.koniec() {
        return Err((UPOZ_DECODE_ERROR, "HelloRetryRequest: údaje za rozšíreniami"));
    }
    let (mut verzia, mut skupina, mut cookie) = (None, None, None);
    let mut videne = Vec::new();
    while !r.koniec() {
        let typ = r.u16().map_err(skratene)?;
        let mut d = Citac::novy(r.vektor2().map_err(skratene)?);
        // každé rozšírenie najviac raz (4.2)
        if videne.contains(&typ) {
            return zly("HelloRetryRequest: rozšírenie dvakrát");
        }
        videne.push(typ);
        // v HelloRetryRequest smú byť len supported_versions, cookie a key_share (4.1.4)
        match typ {
            ROZ_SUPPORTED_VERSIONS => verzia = Some(d.u16().map_err(skratene)?),
            ROZ_KEY_SHARE => {
                let g = d.u16().map_err(skratene)?;
                // skupina musí byť v supported_groups a nesmie byť tá, ktorej podiel už server má (4.2.8)
                if !SKUPINY.contains(&g) {
                    return zly("HelloRetryRequest: skupina mimo ponuky");
                }
                if g == poslana {
                    return zly("HelloRetryRequest: skupina, ktorej kľúč už server má");
                }
                skupina = Some(g);
            }
            ROZ_COOKIE => {
                let k = d.vektor2().map_err(skratene)?;
                if k.is_empty() {
                    return Err((UPOZ_DECODE_ERROR, "HelloRetryRequest: prázdne cookie"));
                }
                cookie = Some(k.to_vec());
            }
            _ => return Err((UPOZ_UNSUPPORTED_EXTENSION, "HelloRetryRequest: neočakávané rozšírenie")),
        }
        if !d.koniec() {
            return Err((UPOZ_DECODE_ERROR, "HelloRetryRequest: dĺžka rozšírenia"));
        }
    }
    if verzia != Some(TLS13) {
        return zly("HelloRetryRequest: supported_versions nie je TLS 1.3");
    }
    // HelloRetryRequest, ktorý by ClientHello nezmenil, je chyba (4.1.4)
    if skupina.is_none() && cookie.is_none() {
        return zly("HelloRetryRequest bez zmeny ClientHello");
    }
    Ok(HelloRetry { sada, skupina, cookie })
}

/// Tajný kľúč dohody na krivke NIST (RFC 8446 4.2.8.2, RFC 8422 5.10). Vzniká až vtedy, keď krivku zvolí server
/// (HelloRetryRequest v TLS 1.3, ServerKeyExchange v TLS 1.2) – chladný systém nerobí zbytočnú prácu.
enum TajnyNist {
    P256([u8; 32]),
    P384([u8; 48]),
}

impl TajnyNist {
    /// Nový tajný kľúč pre `skupina` (secp256r1 alebo secp384r1) z náhody jadra – 40 B, resp. 56 B (FIPS 186-5
    /// A.2.1) – a verejný kľúč 04 ‖ X ‖ Y (65 B, resp. 97 B; SEC 1 v2 2.3.3). Náhoda zo samých núl je pokazený
    /// zdroj – spojenie sa nenadviaže.
    fn novy(skupina: u16, nahoda: &mut dyn FnMut(&mut [u8])) -> Result<(TajnyNist, Vec<u8>), Chyba> {
        let mut napln = |c: &mut [u8]| {
            nahoda(c);
            if c.iter().fold(0u8, |a, &b| a | b) == 0 {
                return Err(Chyba::Spojenie(io::Error::other("zdroj náhody vrátil samé nuly")));
            }
            Ok(())
        };
        match skupina {
            SKUPINA_SECP256R1 => {
                let mut c = [0u8; 40];
                napln(&mut c)?;
                let d = p256::tajny_kluc(&c);
                c.fill(0);
                Ok((TajnyNist::P256(d), p256::verejny_kluc(&d).to_vec()))
            }
            SKUPINA_SECP384R1 => {
                let mut c = [0u8; NAHODA_NIST];
                napln(&mut c)?;
                let d = p384::tajny_kluc(&c);
                c.fill(0);
                Ok((TajnyNist::P384(d), p384::verejny_kluc(&d).to_vec()))
            }
            _ => Err(Chyba::Protokol("skupina nie je krivka NIST z ponuky")),
        }
    }

    /// Spoločné tajomstvo = súradnica x bodu d·Q (RFC 8446 7.4.2, RFC 8422 5.10) s kľúčom servera `verejny`. Kľúč
    /// servera, ktorý nie je bod krivky (SEC 1 v2 3.2.2.1), je chyba s textom pre upozornenie illegal_parameter.
    /// Tajný kľúč sa potom zmaže.
    fn spolocne(self, verejny: &[u8]) -> Result<Vec<u8>, &'static str> {
        match self {
            TajnyNist::P256(mut d) => {
                let s = p256::spolocne_tajomstvo(&d, verejny);
                d.fill(0);
                s.map(|s| s.to_vec()).ok_or("kľúč secp256r1 servera nie je bod krivky")
            }
            TajnyNist::P384(mut d) => {
                let s = p384::spolocne_tajomstvo(&d, verejny);
                d.fill(0);
                s.map(|s| s.to_vec()).ok_or("kľúč secp384r1 servera nie je bod krivky")
            }
        }
    }
}

/// Zruší výmenu pred kľúčmi výmeny: pošle nešifrované fatálne upozornenie `kod` (RFC 8446 6, 6.2) a vráti chybu.
/// Chyba zápisu sa ignoruje – výmena sa ruší tak či tak.
fn zrus<S: Write>(prud: &mut S, kod: u8, popis: &'static str) -> Chyba {
    let _ = prud.write_all(&[ZAZNAM_UPOZORNENIE, 3, 3, 0, 2, 2, kod]).and_then(|_| prud.flush());
    Chyba::Protokol(popis)
}

/// Nešifrovaný záznam výmeny so správou `sprava`; `verzia` záznamu je 0x0301 len pre prvý ClientHello (5.1).
fn zaznam_vymeny(sprava: &[u8], verzia: u16) -> Vec<u8> {
    let mut z =
        vec![ZAZNAM_VYMENA, (verzia >> 8) as u8, verzia as u8, (sprava.len() >> 8) as u8, sprava.len() as u8];
    z.extend_from_slice(sprava);
    z
}

/// Prečíta nešifrovanú správu ServerHello alebo HelloRetryRequest (obe majú typ 2) celú, so zahodením
/// ChangeCipherSpec z režimu kompatibility (D.4). Vráti aj ďalšie bajty výmeny z toho istého záznamu – v TLS 1.3
/// tam nesmie byť nič, v TLS 1.2 tam býva Certificate (RFC 5246 7.3).
fn citaj_server_hello_spravu<S: Read>(prud: &mut S) -> Result<(Vec<u8>, Vec<u8>), Chyba> {
    let mut buf = Vec::new();
    let sprava = loop {
        let (typ, _, telo) = citaj_zaznam(prud)?;
        match typ {
            ZAZNAM_VYMENA => buf.extend_from_slice(&telo),
            ZAZNAM_UPOZORNENIE => return Err(upozornenie(&telo)),
            ZAZNAM_CCS => continue,
            _ => return Err(Chyba::Protokol("očakávaný ServerHello")),
        }
        if buf.len() >= 4 {
            let n = ((buf[1] as usize) << 16) | ((buf[2] as usize) << 8) | buf[3] as usize;
            if buf[0] != SERVER_HELLO {
                return Err(Chyba::Protokol("očakávaný ServerHello"));
            }
            // H115: dĺžka zo siete (až 16 MiB) – ServerHello má desiatky bajtov, viac sa nezbiera do pamäte
            if n > NAJVIAC_SPRAVA {
                return Err(Chyba::Protokol("ServerHello je príliš dlhý"));
            }
            if buf.len() >= 4 + n {
                let s: Vec<u8> = buf.drain(..4 + n).collect();
                break s;
            }
        }
    };
    Ok((sprava, buf))
}

/// Je správa typu ServerHello v skutočnosti HelloRetryRequest? (náhodná hodnota HRR, RFC 8446 4.1.3)
fn je_hrr(sprava: &[u8]) -> bool {
    sprava.get(6..38) == Some(&HRR[..])
}

/// Tajomstvá výmeny (RFC 8446 7.1) po ServerHello.
struct Rozvrh {
    hash: Hash,
    vymena: Vec<u8>,
}

impl Rozvrh {
    /// Handshake Secret = HKDF-Extract(Derive-Secret(Early Secret, „derived“, „“), (EC)DHE); bez PSK.
    fn novy(hash: Hash, ecdhe: &[u8]) -> Rozvrh {
        let nuly = vec![0u8; hash.dlzka()];
        let skore = hash.extrahuj(&[], &nuly);
        let odvodene = hash.odvod(&skore, "derived", &hash.z(b""));
        Rozvrh { hash, vymena: hash.extrahuj(&odvodene, ecdhe) }
    }

    fn hlavne(&self) -> Vec<u8> {
        let h = self.hash;
        let odvodene = h.odvod(&self.vymena, "derived", &h.z(b""));
        h.extrahuj(&odvodene, &vec![0u8; h.dlzka()])
    }
}

/// Spojenie TLS 1.3 alebo TLS 1.2 nad prúdom `S` – po [`nadviaz`] je to `Read + Write` pre aplikačné dáta.
pub struct Tls<S> {
    prud: S,
    citanie: Smer,
    zapis: Smer,
    /// prijaté, ešte neprečítané aplikačné dáta
    prijate: Vec<u8>,
    precitane: usize,
    /// rozpracované správy výmeny po nadviazaní (NewSessionTicket, KeyUpdate)
    vymena: Vec<u8>,
    koniec: bool,
    /// H115: spojenie skončilo koncom TCP bez upozornenia close_notify ([`Tls::bez_close_notify`])
    skratene: bool,
    /// dohodnutá sada – aj verzia ([`Sada::je_tls12`])
    pub sada: Sada,
    /// dohodnutý protokol (ALPN), ak ho server zvolil
    pub alpn: Option<String>,
}

impl<S> std::fmt::Debug for Tls<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tls({}, čítanie {:?}, zápis {:?})", self.sada.meno(), self.citanie, self.zapis)
    }
}

/// Prečíta jeden záznam: (typ, hlavička, telo).
fn citaj_zaznam<S: Read>(s: &mut S) -> Result<(u8, [u8; 5], Vec<u8>), Chyba> {
    let mut h = [0u8; 5];
    s.read_exact(&mut h)?;
    let n = u16::from_be_bytes([h[3], h[4]]) as usize;
    if n > NAJVIAC_SIFRA {
        return Err(Chyba::Protokol("záznam dlhší ako 2^14 + 256"));
    }
    let mut telo = vec![0u8; n];
    s.read_exact(&mut telo)?;
    Ok((h[0], h, telo))
}

fn upozornenie(obsah: &[u8]) -> Chyba {
    match obsah {
        [_, 0] => Chyba::Spojenie(io::Error::new(io::ErrorKind::UnexpectedEof, "server zavrel spojenie")),
        [_, kod] => Chyba::Upozornenie(*kod),
        _ => Chyba::Protokol("upozornenie"),
    }
}

/// Nadviaže spojenie TLS 1.3 (alebo TLS 1.2, ak server inú nevie) so serverom `meno` cez hotový prúd (TCP).
/// `nahoda` naplní bajty náhodou z jadra – spolu 96 B (tajný kľúč X25519, náhodná hodnota ClientHello,
/// legacy_session_id); ak server zvolí secp256r1 alebo secp384r1 (TLS 1.3 cez HelloRetryRequest, alebo TLS 1.2
/// v ServerKeyExchange), ešte 40 B, resp. 56 B na tajný kľúč (FIPS 186-5 A.2.1). Obe cesty sa vylučujú (TLS 1.2
/// po HelloRetryRequest sa odmietne), najviac je to teda [`NAHODA_NAJVIAC`] = 96 + 56 B.
/// Poradie ponuky sád podľa hardvéru tohto procesora ([`aes_v_hardveri`], H123).
pub fn nadviaz<S: Read + Write>(
    prud: S,
    meno: &str,
    overovac: &dyn Overovac,
    nahoda: &mut dyn FnMut(&mut [u8]),
) -> Result<Tls<S>, Chyba> {
    nadviaz_s(prud, meno, overovac, nahoda, aes_v_hardveri())
}

/// Ako [`nadviaz`], ale poradie ponuky sád určí `aes_hw` ([`ponuka`]) – skúšky oboch poradí na jednom procesore.
fn nadviaz_s<S: Read + Write>(
    mut prud: S,
    meno: &str,
    overovac: &dyn Overovac,
    nahoda: &mut dyn FnMut(&mut [u8]),
    aes_hw: bool,
) -> Result<Tls<S>, Chyba> {
    let mut tajny = [0u8; 32];
    nahoda(&mut tajny);
    let verejny = sklenik_korene::verejny_kluc(&tajny);
    let mut nahodne = [0u8; 32];
    nahoda(&mut nahodne);
    let mut relacia = [0u8; 32];
    nahoda(&mut relacia);
    let ch = client_hello_s(meno, &nahodne, &relacia, SKUPINA_X25519, &verejny, None, aes_hw);
    prud.write_all(&zaznam_vymeny(&ch, 0x0301))?;
    prud.flush()?;

    // ServerHello (nešifrovaný) alebo HelloRetryRequest – môže prísť aj CCS z režimu kompatibility
    let (mut sh_sprava, zvysok) = citaj_server_hello_spravu(&mut prud)?;
    // TLS 1.2: ServerHello bez supported_versions (RFC 8446 4.2.1) – výmenu dokončí modul tls12
    if tls12::zvolil_tls12(&sh_sprava[4..])? {
        let klient = tls12::Klient {
            ch: &ch,
            nahodne: &nahodne,
            relacia: &relacia,
            x25519: std::mem::take(&mut tajny),
            nahoda,
        };
        return tls12::nadviaz(prud, meno, overovac, klient, &sh_sprava, zvysok);
    }
    if !zvysok.is_empty() {
        return Err(Chyba::Protokol("nešifrované údaje po ServerHello"));
    }
    // správy výmeny pred ServerHello v prepise: ClientHello, po HelloRetryRequest message_hash ‖ HRR ‖ ClientHello2
    let mut pred_sh = ch;
    let mut skupina = SKUPINA_X25519;
    let mut tajny_nist: Option<TajnyNist> = None;
    let mut sada_hrr = None;
    if je_hrr(&sh_sprava) {
        let hrr = precitaj_hrr(&sh_sprava[4..], &relacia, skupina).map_err(|(k, c)| zrus(&mut prud, k, c))?;
        let mut verejny_ch2 = verejny.to_vec();
        // precitaj_hrr pustí len skupinu z ponuky inú ako X25519 – krivku NIST (secp256r1, secp384r1)
        if let Some(g) = hrr.skupina {
            let (d, q) = TajnyNist::novy(g, nahoda)?;
            verejny_ch2 = q;
            tajny_nist = Some(d);
            skupina = g;
        }
        // prepis (4.4.1): ClientHello1 nahradí message_hash ‖ 00 00 Hash.length ‖ Hash(ClientHello1)
        let h = hrr.sada.hash();
        let mut p = vec![MESSAGE_HASH, 0, 0, h.dlzka() as u8];
        p.extend_from_slice(&h.z(&pred_sh));
        p.extend_from_slice(&sh_sprava);
        let ch2 =
            client_hello_s(meno, &nahodne, &relacia, skupina, &verejny_ch2, hrr.cookie.as_deref(), aes_hw);
        // režim kompatibility (D.4): jediný CCS hneď pred druhým ClientHello, potom už nie
        let mut z = vec![ZAZNAM_CCS, 3, 3, 0, 1, 1];
        z.extend_from_slice(&zaznam_vymeny(&ch2, 0x0303));
        prud.write_all(&z)?;
        prud.flush()?;
        p.extend_from_slice(&ch2);
        pred_sh = p;
        sada_hrr = Some(hrr.sada);
        let zvysok;
        (sh_sprava, zvysok) = citaj_server_hello_spravu(&mut prud)?;
        if je_hrr(&sh_sprava) {
            return Err(zrus(&mut prud, UPOZ_UNEXPECTED_MESSAGE, "druhý HelloRetryRequest"));
        }
        // HelloRetryRequest zvolil TLS 1.3 – ServerHello ju musí zachovať (4.1.4)
        if tls12::zvolil_tls12(&sh_sprava[4..])? {
            return Err(zrus(&mut prud, UPOZ_ILLEGAL_PARAMETER, "TLS 1.2 po HelloRetryRequest"));
        }
        if !zvysok.is_empty() {
            return Err(Chyba::Protokol("nešifrované údaje po ServerHello"));
        }
    }
    let sh = precitaj_server_hello(&sh_sprava[4..], &relacia, skupina)?;
    // po HelloRetryRequest musí ServerHello zvoliť tú istú sadu (4.1.4)
    if sada_hrr.is_some_and(|s| s != sh.sada) {
        return Err(zrus(
            &mut prud,
            UPOZ_ILLEGAL_PARAMETER,
            "sada v ServerHello iná ako v HelloRetryRequest",
        ));
    }
    let hash = sh.sada.hash();
    let mut prepis = Prepis::novy(hash);
    prepis.pridaj(&pred_sh);
    prepis.pridaj(&sh_sprava);
    let spolocne = match tajny_nist.take() {
        // neplatný bod servera (SEC 1 3.2.2.1, RFC 8446 4.2.8.2) → illegal_parameter
        Some(d) => d.spolocne(&sh.verejny).map_err(|c| zrus(&mut prud, UPOZ_ILLEGAL_PARAMETER, c))?,
        None => {
            let k: [u8; 32] =
                sh.verejny.as_slice().try_into().map_err(|_| Chyba::Protokol("dĺžka kľúča X25519"))?;
            sklenik_korene::spolocne_tajomstvo(&tajny, &k)
                .ok_or(Chyba::Protokol("kľúč X25519 servera je nulový"))?
                .to_vec()
        }
    };
    tajny.fill(0);
    let rozvrh = Rozvrh::novy(hash, &spolocne);
    let po_sh = prepis.odtlacok();
    let c_hs = hash.odvod(&rozvrh.vymena, "c hs traffic", &po_sh);
    let s_hs = hash.odvod(&rozvrh.vymena, "s hs traffic", &po_sh);
    let mut citanie = Smer::z_tajomstva(sh.sada, s_hs.clone());
    let mut zapis_hs = Smer::z_tajomstva(sh.sada, c_hs.clone());

    // zašifrované správy servera: EncryptedExtensions, [CertificateRequest], Certificate, CertificateVerify, Finished
    let mut kluc_servera: Option<VerejnyKluc> = None;
    let mut ziada_certifikat: Option<Vec<u8>> = None;
    let mut alpn = None;
    let mut ocakavam = ENCRYPTED_EXTENSIONS;
    let mut vymena: Vec<u8> = Vec::new();
    'vymena: loop {
        let (typ, h, telo) = citaj_zaznam(&mut prud)?;
        match typ {
            ZAZNAM_CCS => continue,
            ZAZNAM_UPOZORNENIE => return Err(upozornenie(&telo)),
            ZAZNAM_DATA => {}
            _ => return Err(Chyba::Protokol("nešifrovaný záznam počas výmeny")),
        }
        let (vnutorny, obsah) = citanie.desifruj(&h, &telo)?;
        match vnutorny {
            ZAZNAM_VYMENA => vymena.extend_from_slice(&obsah),
            ZAZNAM_UPOZORNENIE => return Err(upozornenie(&obsah)),
            _ => return Err(Chyba::Protokol("očakávaná správa výmeny")),
        }
        if vymena.len() > NAJVIAC_SPRAVA + 4 {
            return Err(Chyba::Protokol("správa výmeny je príliš dlhá"));
        }
        while vymena.len() >= 4 {
            let n = ((vymena[1] as usize) << 16) | ((vymena[2] as usize) << 8) | vymena[3] as usize;
            if n > NAJVIAC_SPRAVA {
                return Err(Chyba::Protokol("správa výmeny je príliš dlhá"));
            }
            if vymena.len() < 4 + n {
                break;
            }
            let sprava: Vec<u8> = vymena.drain(..4 + n).collect();
            let (druh, telo) = (sprava[0], &sprava[4..]);
            match (ocakavam, druh) {
                (ENCRYPTED_EXTENSIONS, ENCRYPTED_EXTENSIONS) => {
                    let mut c = Citac::novy(telo);
                    let mut r = Citac::novy(c.vektor2()?);
                    while !r.koniec() {
                        let t = r.u16()?;
                        let d = r.vektor2()?;
                        if t == ROZ_ALPN {
                            let mut a = Citac::novy(d);
                            let mut zoznam = Citac::novy(a.vektor2()?);
                            alpn = Some(String::from_utf8_lossy(zoznam.vektor1()?).into_owned());
                        }
                    }
                    ocakavam = CERTIFICATE;
                }
                (CERTIFICATE, CERTIFICATE_REQUEST) => {
                    let mut c = Citac::novy(telo);
                    ziada_certifikat = Some(c.vektor1()?.to_vec());
                }
                (CERTIFICATE, CERTIFICATE) => {
                    let mut c = Citac::novy(telo);
                    let _kontext = c.vektor1()?;
                    let mut zoznam = Citac::novy(c.vektor3()?);
                    let mut retaz = Vec::new();
                    while !zoznam.koniec() {
                        retaz.push(zoznam.vektor3()?.to_vec());
                        let _rozsirenia = zoznam.vektor2()?;
                    }
                    if retaz.is_empty() {
                        return Err(Chyba::Overenie("server neposlal certifikát".into()));
                    }
                    kluc_servera = Some(overovac.over_retaz(&retaz, meno).map_err(Chyba::Overenie)?);
                    ocakavam = CERTIFICATE_VERIFY;
                }
                (CERTIFICATE_VERIFY, CERTIFICATE_VERIFY) => {
                    let mut c = Citac::novy(telo);
                    let schema = c.u16()?;
                    let podpis = c.vektor2()?;
                    if !PODPISY.contains(&schema) || matches!(schema, 0x0401 | 0x0501 | 0x0601) {
                        // PKCS #1 v1.5 smie byť len v certifikátoch, nie v CertificateVerify (RFC 8446 4.2.3)
                        return Err(Chyba::Overenie(format!("podpisová schéma 0x{schema:04x}")));
                    }
                    let mut obsah = vec![0x20u8; 64];
                    obsah.extend_from_slice(b"TLS 1.3, server CertificateVerify\0");
                    obsah.extend_from_slice(&prepis.odtlacok());
                    let k =
                        kluc_servera.as_ref().ok_or(Chyba::Protokol("CertificateVerify bez certifikátu"))?;
                    overovac.over_podpis(k, schema, &obsah, podpis).map_err(Chyba::Overenie)?;
                    ocakavam = FINISHED;
                }
                (FINISHED, FINISHED) => {
                    let kluc = hash.menovka(&s_hs, "finished", &[], hash.dlzka());
                    let ocakavane = hash.hmac(&kluc, &prepis.odtlacok());
                    if !rovnake(&ocakavane, telo) {
                        return Err(Chyba::ZlaVymena);
                    }
                    prepis.pridaj(&sprava);
                    break 'vymena;
                }
                _ => return Err(Chyba::Protokol("neočakávaná správa výmeny")),
            }
            prepis.pridaj(&sprava);
        }
    }
    if !vymena.is_empty() {
        return Err(Chyba::Protokol("údaje za Finished servera v tom istom kľúči"));
    }
    // aplikačné kľúče z prepisu po Finished servera
    let po_fin = prepis.odtlacok();
    let hlavne = rozvrh.hlavne();
    let c_ap = hash.odvod(&hlavne, "c ap traffic", &po_fin);
    let s_ap = hash.odvod(&hlavne, "s ap traffic", &po_fin);

    // druhý let klienta: CCS (D.4 – len ak nešiel pred druhým ClientHello), [prázdny Certificate], Finished –
    // kľúčmi výmeny
    let mut let2 = if sada_hrr.is_some() { Vec::new() } else { vec![ZAZNAM_CCS, 3, 3, 0, 1, 1] };
    if let Some(kontext) = ziada_certifikat {
        let mut t = Vec::new();
        t.push(kontext.len() as u8);
        t.extend_from_slice(&kontext);
        t.extend_from_slice(&[0, 0, 0]);
        let sprava = sprava_vymeny(CERTIFICATE, &t);
        prepis.pridaj(&sprava);
        let2.extend(zapis_hs.zasifruj(ZAZNAM_VYMENA, &sprava));
    }
    let kluc = hash.menovka(&c_hs, "finished", &[], hash.dlzka());
    let fin = sprava_vymeny(FINISHED, &hash.hmac(&kluc, &prepis.odtlacok()));
    let2.extend(zapis_hs.zasifruj(ZAZNAM_VYMENA, &fin));
    prud.write_all(&let2)?;
    prud.flush()?;

    Ok(Tls {
        prud,
        citanie: Smer::z_tajomstva(sh.sada, s_ap),
        zapis: Smer::z_tajomstva(sh.sada, c_ap),
        prijate: Vec::new(),
        precitane: 0,
        vymena: Vec::new(),
        koniec: false,
        skratene: false,
        sada: sh.sada,
        alpn,
    })
}

impl<S> Tls<S> {
    /// Prúd pod šifrovaním (napr. na nastavenie limitov TCP).
    pub fn prud(&self) -> &S {
        &self.prud
    }

    /// H54: v spojení nič nezostalo – žiadne dešifrované a neprečítané dáta, žiadna rozpracovaná správa výmeny
    /// a server spojenie neukončil (close_notify, koniec TCP). Len také smie čakať v bazéne na ďalšiu požiadavku.
    pub fn bez_zvysku(&self) -> bool {
        !self.koniec && self.precitane >= self.prijate.len() && self.vymena.is_empty()
    }

    /// H115 (nález H113): server ukončil spojenie koncom TCP **bez** upozornenia close_notify (RFC 8446 6.1,
    /// RFC 5246 7.2.1) – koniec mohol podvrhnúť ktokoľvek na ceste (útok skrátením). Dáta pred ním sú overené,
    /// ale nemusia byť celé: odpoveď HTTP „do konca spojenia“ je potom neúplná ([`crate::http::Telo`]).
    pub fn bez_close_notify(&self) -> bool {
        self.skratene
    }
}

impl<S: Read + Write> Tls<S> {
    /// Spracuje správy výmeny po nadviazaní: NewSessionTicket sa ignoruje, KeyUpdate obnoví kľúč (a odpovie).
    fn po_vymene(&mut self, obsah: &[u8]) -> Result<(), Chyba> {
        self.vymena.extend_from_slice(obsah);
        while self.vymena.len() >= 4 {
            let n = ((self.vymena[1] as usize) << 16)
                | ((self.vymena[2] as usize) << 8)
                | self.vymena[3] as usize;
            if n > NAJVIAC_SPRAVA {
                return Err(Chyba::Protokol("správa po výmene je príliš dlhá"));
            }
            if self.vymena.len() < 4 + n {
                break;
            }
            let sprava: Vec<u8> = self.vymena.drain(..4 + n).collect();
            match sprava[0] {
                NEW_SESSION_TICKET => {}
                KEY_UPDATE => {
                    let ziada = sprava.get(4) == Some(&1);
                    self.citanie.aktualizuj();
                    if ziada {
                        let z = self.zapis.zasifruj(ZAZNAM_VYMENA, &sprava_vymeny(KEY_UPDATE, &[0]));
                        self.prud.write_all(&z)?;
                        self.zapis.aktualizuj();
                    }
                }
                _ => return Err(Chyba::Protokol("neočakávaná správa po výmene")),
            }
        }
        Ok(())
    }

    /// Pošle upozornenie close_notify (RFC 8446 6.1).
    pub fn zavri(&mut self) -> io::Result<()> {
        let z = self.zapis.zasifruj(ZAZNAM_UPOZORNENIE, &[1, 0]);
        self.prud.write_all(&z)?;
        self.prud.flush()
    }
}

impl<S: Read + Write> Read for Tls<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.sada.je_tls12() {
            return tls12::citaj(self, buf);
        }
        while self.precitane >= self.prijate.len() {
            if self.koniec {
                return Ok(0);
            }
            let (typ, h, telo) = match citaj_zaznam(&mut self.prud) {
                Ok(z) => z,
                Err(Chyba::Spojenie(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    // spojenie skončilo bez close_notify – pri HTTP s dĺžkou tela to rozhodne vyššia vrstva
                    // (H115: telo do konca spojenia je neúplné – [`Tls::bez_close_notify`])
                    self.koniec = true;
                    self.skratene = true;
                    return Ok(0);
                }
                Err(e) => return Err(e.into()),
            };
            if typ == ZAZNAM_CCS {
                continue;
            }
            if typ != ZAZNAM_DATA {
                return Err(Chyba::Protokol("nešifrovaný záznam po výmene").into());
            }
            let (vnutorny, obsah) = self.citanie.desifruj(&h, &telo)?;
            match vnutorny {
                ZAZNAM_DATA => {
                    self.prijate = obsah;
                    self.precitane = 0;
                }
                ZAZNAM_VYMENA => self.po_vymene(&obsah)?,
                ZAZNAM_UPOZORNENIE => match upozornenie(&obsah) {
                    Chyba::Spojenie(_) => {
                        self.koniec = true;
                        return Ok(0);
                    }
                    e => return Err(e.into()),
                },
                _ => return Err(Chyba::Protokol("neznámy typ záznamu").into()),
            }
        }
        let n = buf.len().min(self.prijate.len() - self.precitane);
        buf[..n].copy_from_slice(&self.prijate[self.precitane..self.precitane + n]);
        self.precitane += n;
        Ok(n)
    }
}

impl<S: Read + Write> Write for Tls<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = buf.len().min(NAJVIAC_OBSAH);
        let z = self.zapis.zasifruj(ZAZNAM_DATA, &buf[..n]);
        self.prud.write_all(&z)?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.prud.flush()
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use orchidea_kryptografia::sha2::z_hex;

    // RFC 8448, kap. 3 „Simple 1-RTT Handshake“
    const CH: &str = "010000c00303cb34ecb1e78163ba1c38c6dacb196a6dffa21a8d9912ec18a2ef6283024dece7000006130113031302\
        010000910000000b0009000006736572766572ff01000100000a00140012001d0017001800190100010101020103010400230000\
        003300260024001d002099381de560e4bd43d23d8e435a7dbafeb3c06e51c13cae4d5413691e529aaf2c002b0003020304000d00\
        20001e040305030603020308040805080604010501060102010402050206020202002d00020101001c00024001";
    const SH: &str = "020000560303a6af06a4121860dc5e6e60249cd34c95930c8ac5cb1434dac155772ed3e2692800130100002e0033002400\
        1d0020c9828876112095fe66762bdbf7c672e156d6cc253b833df1dd69b1b04e751f0f002b00020304";
    const KLIENT_TAJNY: &str = "49af42ba7f7994852d713ef2784bcbcaa7911de26adc5642cb634540e7ea5005";

    #[test]
    fn rozvrh_klucov_rfc8448() {
        let ch = z_hex(CH);
        let sh = z_hex(SH);
        assert_eq!((ch.len(), sh.len()), (196, 90), "dĺžky správ podľa RFC 8448");
        let tajny: [u8; 32] = z_hex(KLIENT_TAJNY).try_into().unwrap();
        let relacia = [0u8; 32];
        // ServerHello z RFC 8448 má prázdne legacy_session_id_echo – rozbor tela overí len sadu a kľúč
        let mut telo = sh[4..].to_vec();
        assert_eq!(telo[34], 0, "prázdne session id");
        telo.splice(34..35, std::iter::once(32u8).chain(relacia));
        let s = precitaj_server_hello(&telo, &relacia, SKUPINA_X25519).unwrap();
        assert_eq!((s.sada, s.skupina), (Sada::Aes128Gcm, SKUPINA_X25519));
        let spolocne =
            sklenik_korene::spolocne_tajomstvo(&tajny, &s.verejny.as_slice().try_into().unwrap()).unwrap();
        let r = Rozvrh::novy(Hash::S256, &spolocne);
        assert_eq!(
            r.vymena,
            z_hex("1dc826e93606aa6fdc0aadc12f741b01046aa6b99f691ed221a9f0ca043fbeac"),
            "handshake secret"
        );
        let mut p = Prepis::novy(Hash::S256);
        p.pridaj(&ch);
        p.pridaj(&sh);
        let o = p.odtlacok();
        assert_eq!(
            Hash::S256.odvod(&r.vymena, "c hs traffic", &o),
            z_hex("b3eddb126e067f35a780b3abf45e2d8f3b1a950738f52e9600746a0e27a55a21")
        );
        let s_hs = Hash::S256.odvod(&r.vymena, "s hs traffic", &o);
        assert_eq!(s_hs, z_hex("b67b7d690cc16c4e75e54213cb2d37b4e9c912bcded9105d42befd59d391ad38"));
        let k = Hash::S256.menovka(&s_hs, "key", &[], 16);
        let iv = Hash::S256.menovka(&s_hs, "iv", &[], 12);
        assert_eq!((k, iv), (z_hex("3fce516009c21727d0f2e4e86ee403bc"), z_hex("5d313eb2671276ee13000b30")));
        assert_eq!(
            r.hlavne(),
            z_hex("18df06843d13a08bf2a449844c5f8a478001bc4d4c627984d5a41da8d0402919"),
            "master"
        );
    }

    #[test]
    fn client_hello_tvar() {
        let ch = client_hello("example.com", &[1; 32], &[2; 32], &[3; 32]);
        assert_eq!(ch[0], CLIENT_HELLO);
        let n = ((ch[1] as usize) << 16) | ((ch[2] as usize) << 8) | ch[3] as usize;
        assert_eq!(n + 4, ch.len());
        let mut c = Citac::novy(&ch[4..]);
        assert_eq!(c.u16().unwrap(), 0x0303);
        assert_eq!(c.bajty(32).unwrap(), &[1; 32]);
        assert_eq!(c.vektor1().unwrap(), &[2; 32]);
        let sady: Vec<u16> =
            c.vektor2().unwrap().chunks(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect();
        assert_eq!(
            sady,
            if aes_v_hardveri() { SADY_HW } else { SADY_SOFT },
            "najprv TLS 1.3, potom TLS 1.2 – len ECDHE a AEAD, poradie podľa hardvéru (H123)"
        );
        assert_eq!(c.vektor1().unwrap(), &[0]);
        let mut r = Citac::novy(c.vektor2().unwrap());
        assert!(c.koniec());
        let mut typy = Vec::new();
        while !r.koniec() {
            let t = r.u16().unwrap();
            let d = r.vektor2().unwrap();
            if t == ROZ_SERVER_NAME {
                assert_eq!(&d[5..], b"example.com");
            }
            if t == ROZ_KEY_SHARE {
                assert_eq!(&d[2..6], &[0x00, 0x1d, 0x00, 0x20]);
                assert_eq!(&d[6..], &[3; 32]);
            }
            if t == ROZ_SUPPORTED_GROUPS {
                assert_eq!(d, &[0, 6, 0x00, 0x1d, 0x00, 0x17, 0x00, 0x18], "X25519, secp256r1, secp384r1");
            }
            if t == ROZ_SUPPORTED_VERSIONS {
                assert_eq!(d, &[4, 0x03, 0x04, 0x03, 0x03], "TLS 1.3, potom TLS 1.2");
            }
            typy.push(t);
        }
        // ec_point_formats (11), extended_master_secret (23), renegotiation_info (0xff01) pre TLS 1.2
        assert_eq!(typy, [0, 10, 13, 16, 43, 51, 11, 23, 0xff01]);
        let bez_sni = client_hello("10.0.0.1", &[1; 32], &[2; 32], &[3; 32]);
        assert!(bez_sni.len() < ch.len(), "číselná adresa bez SNI");
    }

    /// Sady ClientHello (celá správa výmeny) v poradí ponuky.
    fn sady_ch(ch: &[u8]) -> Vec<u16> {
        let mut c = Citac::novy(&ch[4..]);
        c.bajty(2 + 32).unwrap();
        c.vektor1().unwrap();
        c.vektor2().unwrap().chunks(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect()
    }

    /// H123: ponuka bez inštrukcií AES – ChaCha20-Poly1305 prvá (TLS 1.3, potom TLS 1.2: ECDSA pred RSA).
    const SADY_SOFT: [u16; 9] = [0x1303, 0x1301, 0x1302, 0xcca9, 0xcca8, 0xc02b, 0xc02f, 0xc02c, 0xc030];
    /// H123: ponuka s inštrukciami AES a PMULL – AES-128-GCM, AES-256-GCM, ChaCha20-Poly1305 posledná.
    const SADY_HW: [u16; 9] = [0x1301, 0x1302, 0x1303, 0xc02b, 0xc02f, 0xc02c, 0xc030, 0xcca9, 0xcca8];

    /// H123: poradie ponuky podľa hardvéru (detekcia vstreknutá cez `aes_hw`) – množina sád, rozšírenia aj dĺžka
    /// ClientHello sú v oboch poradiach rovnaké; bez vstrekovania rozhodne tento procesor (to isté ako `aes_hw`
    /// v riadku denníka FILM_SIET).
    #[test]
    fn poradie_ponuky_podla_hardveru() {
        let ch = |hw| client_hello_s("example.com", &[1; 32], &[2; 32], SKUPINA_X25519, &[3; 32], None, hw);
        let (hw, soft) = (ch(true), ch(false));
        assert_eq!(sady_ch(&hw), SADY_HW, "s inštrukciami AES: AES-GCM prvé, ChaCha20 posledná");
        assert_eq!(sady_ch(&soft), SADY_SOFT, "bez nich (RPi 3, RPi 4/400): ChaCha20 prvá");
        assert_eq!(ponuka(true), PONUKA_HW);
        assert_eq!(ponuka(false), PONUKA_SOFT);
        let (mut a, mut b) = (sady_ch(&hw), sady_ch(&soft));
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "tá istá množina sád");
        let (rh, rs) = (rozober_ch(&hw), rozober_ch(&soft));
        assert_eq!((rh.relacia, rh.rozsirenia), (rs.relacia, rs.rozsirenia), "rozšírenia bez zmeny");
        assert_eq!(hw.len(), soft.len());
        assert_eq!(aes_v_hardveri(), Cesta::zistena().hardver());
        assert_eq!(client_hello("example.com", &[1; 32], &[2; 32], &[3; 32]), ch(aes_v_hardveri()));
        println!(
            "ponuka na tomto procesore ({}): {}",
            Cesta::zistena().meno(),
            if aes_v_hardveri() { "AES-GCM prvé" } else { "ChaCha20-Poly1305 prvá" }
        );
    }

    #[test]
    fn zaznam_tam_a_spat_a_poskodenie() {
        for sada in PONUKA_SOFT {
            let tajomstvo = vec![7u8; sada.hash().dlzka()];
            let mut a = Smer::z_tajomstva(sada, tajomstvo.clone());
            let mut b = Smer::z_tajomstva(sada, tajomstvo);
            for sprava in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"", &[0xab; 300]] {
                let z = a.zasifruj(ZAZNAM_DATA, sprava);
                let h: [u8; 5] = z[..5].try_into().unwrap();
                assert_eq!(&h[..3], &[23, 3, 3]);
                let (t, o) = b.desifruj(&h, &z[5..]).unwrap();
                assert_eq!((t, o.as_slice()), (ZAZNAM_DATA, sprava));
            }
            let mut z = a.zasifruj(ZAZNAM_DATA, b"tajne");
            let h: [u8; 5] = z[..5].try_into().unwrap();
            z[7] ^= 1;
            assert!(matches!(b.clone().desifruj(&h, &z[5..]), Err(Chyba::ZlyZaznam)));
            // poradové číslo: ten istý záznam druhý raz sa nedešifruje (iný nonce)
            let z = a.zasifruj(ZAZNAM_DATA, b"raz");
            let h: [u8; 5] = z[..5].try_into().unwrap();
            let mut c = b.clone();
            assert!(c.desifruj(&h, &z[5..]).is_err(), "c je o záznam pozadu");
        }
    }

    fn urandom(b: &mut [u8]) {
        std::fs::File::open("/dev/urandom").unwrap().read_exact(b).unwrap();
    }

    /// Spustí program a skončí skúšku, ak zlyhá.
    fn prikaz(d: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new(args[0])
            .args(&args[1..])
            .current_dir(d)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(ok.success(), "{args:?}");
    }

    /// **H158 (CI 9. 12., beh a8c2989):** spustí `openssl s_server` (rozhodca) s `args` v priečinku `d` na voľnom
    /// porte a pripojí sa naň; `-accept` doplní sám. Port pridelí jadro (bind na 0) a server potvrdí počúvanie
    /// riadkom `ACCEPT` – až potom sa klient pripojí. Keď port medzitým vzal iný proces, s_server bind nezvládne a
    /// skončí bez `ACCEPT` (s kódom 0) – skúsi sa ďalší port. Predtým pevné porty 44330/45330 + pid z dočasného
    /// rozsahu jadra (32768–60999) a pripojenie bez potvrdenia: keď na porte počúval skúšobný server inej skúšky
    /// (napr. `tls12::skusky::server_https`, bind na 0, „certifikát“ `ec`), klient sa pripojil k nemu a skúška
    /// padla s „certifikát servera: DER: skrátené údaje“ – chyba skúšky, nie klienta. Výstup servera treba držať,
    /// kým server beží (zatvorená rúra by ho pri zápise zhodila).
    pub(crate) fn s_server_openssl(
        d: &std::path::Path,
        args: &[&str],
        konfiguracia: Option<&str>,
    ) -> (std::process::Child, std::net::TcpStream, std::io::BufReader<std::process::ChildStdout>) {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        for _ in 0..20 {
            let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let mut prikaz = Command::new("openssl");
            prikaz
                .arg("s_server")
                .args(args)
                .args(["-accept", &format!("127.0.0.1:{port}")])
                .current_dir(d)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            if let Some(k) = konfiguracia {
                prikaz.env("OPENSSL_CONF", k);
            }
            let mut server = prikaz.spawn().unwrap();
            let mut vystup = std::io::BufReader::new(server.stdout.take().unwrap());
            let mut riadok = String::new();
            let pocuva = loop {
                riadok.clear();
                match vystup.read_line(&mut riadok) {
                    Ok(0) | Err(_) => break false,
                    Ok(_) if riadok.trim_end() == "ACCEPT" => break true,
                    Ok(_) => {}
                }
            };
            if !pocuva {
                let _ = server.kill();
                let _ = server.wait();
                continue;
            }
            let tcp = std::net::TcpStream::connect(("127.0.0.1", port)).expect("s_server počúva");
            tcp.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
            return (server, tcp, vystup);
        }
        panic!("s_server sa nespustil ani na jednom z 20 portov");
    }

    /// Reťaz pre živú skúšku vytvorí program openssl (rozhodca): koreň P-384 → sprostredkujúca RSA 2048 → listy
    /// P-256 a RSA 2048 pre skuska.orchidea.
    fn retaz_openssl(d: &std::path::Path) {
        let ca = "basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n";
        let list = "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n\
                    extendedKeyUsage=serverAuth\nsubjectAltName=DNS:skuska.orchidea\n";
        std::fs::write(d.join("ca.ext"), ca).unwrap();
        std::fs::write(d.join("list.ext"), list).unwrap();
        let o = "openssl";
        prikaz(
            d,
            &[
                o,
                "req",
                "-x509",
                "-newkey",
                "ec",
                "-pkeyopt",
                "ec_paramgen_curve:P-384",
                "-noenc",
                "-days",
                "2",
                "-subj",
                "/CN=Koren skusky",
                "-addext",
                "basicConstraints=critical,CA:TRUE",
                "-addext",
                "keyUsage=critical,keyCertSign",
                "-keyout",
                "koren.key",
                "-out",
                "koren.pem",
            ],
        );
        prikaz(
            d,
            &[
                o,
                "req",
                "-new",
                "-newkey",
                "rsa:2048",
                "-noenc",
                "-subj",
                "/CN=Medzi skusky",
                "-keyout",
                "medzi.key",
                "-out",
                "medzi.csr",
            ],
        );
        prikaz(
            d,
            &[
                o,
                "x509",
                "-req",
                "-in",
                "medzi.csr",
                "-CA",
                "koren.pem",
                "-CAkey",
                "koren.key",
                "-days",
                "2",
                "-sha384",
                "-extfile",
                "ca.ext",
                "-out",
                "medzi.pem",
            ],
        );
        for (meno, kluc) in [("list-ec", "ec"), ("list-rsa", "rsa:2048")] {
            let mut args = vec![o, "req", "-new", "-newkey", kluc];
            if kluc == "ec" {
                args.extend(["-pkeyopt", "ec_paramgen_curve:P-256"]);
            }
            let (k, csr, pem) = (format!("{meno}.key"), format!("{meno}.csr"), format!("{meno}.pem"));
            args.extend(["-noenc", "-subj", "/CN=skuska.orchidea", "-keyout", &k, "-out", &csr]);
            prikaz(d, &args);
            prikaz(
                d,
                &[
                    o,
                    "x509",
                    "-req",
                    "-in",
                    &csr,
                    "-CA",
                    "medzi.pem",
                    "-CAkey",
                    "medzi.key",
                    "-days",
                    "2",
                    "-sha256",
                    "-extfile",
                    "list.ext",
                    "-out",
                    &pem,
                ],
            );
        }
        prikaz(d, &[o, "x509", "-in", "koren.pem", "-outform", "DER", "-out", "koren.der"]);
    }

    #[test]
    #[ignore = "rozhodca: program openssl – v CI `cargo test -p orchidea-siet -- --ignored`"]
    fn proti_openssl_s_server() {
        let d = std::env::temp_dir().join(format!("orchidea-tls-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        retaz_openssl(&d);
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let (overenie, _) =
            crate::x509::Overenie::nove(&[std::fs::read(d.join("koren.der")).unwrap()], teraz);
        let pripoj = |sada: Sada, list: &str, meno: &str| {
            let (cert, kluc) = (format!("{list}.pem"), format!("{list}.key"));
            let (mut server, tcp, _vystup) = s_server_openssl(
                &d,
                &[
                    "-tls1_3",
                    "-www",
                    "-naccept",
                    "1",
                    "-ciphersuites",
                    sada.meno(),
                    "-cert",
                    &cert,
                    "-key",
                    &kluc,
                ]
                .into_iter()
                .chain(["-cert_chain", "medzi.pem"])
                .collect::<Vec<_>>(),
                None,
            );
            let v = nadviaz(tcp, meno, &overenie, &mut urandom).map(|mut t| {
                t.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
                let mut odpoved = String::new();
                t.read_to_string(&mut odpoved).unwrap();
                let _ = t.zavri();
                (t.sada, odpoved)
            });
            let _ = server.kill();
            let _ = server.wait();
            v
        };
        for sada in [Sada::Chacha20Poly1305, Sada::Aes128Gcm, Sada::Aes256Gcm] {
            for list in ["list-ec", "list-rsa"] {
                let (s, odpoved) =
                    pripoj(sada, list, "skuska.orchidea").unwrap_or_else(|e| panic!("{list}: {e}"));
                assert_eq!(s, sada);
                assert!(odpoved.starts_with("HTTP/1.0 200 ok"), "{odpoved}");
                assert!(odpoved.contains(sada.meno()), "server hlási tú istú sadu: {odpoved}");
            }
        }
        // iné meno → overenie zlyhá ešte pred odoslaním čohokoľvek
        let e = pripoj(Sada::Chacha20Poly1305, "list-ec", "iny.orchidea").unwrap_err();
        assert!(matches!(&e, Chyba::Overenie(t) if t.contains("nepatrí menu")), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// H123: `openssl s_server` s predvolenými sadami vyberá podľa poradia klienta (bez SSL_OP_CIPHER_SERVER_PREFERENCE)
    /// – s inštrukciami AES dostane klient AES-128-GCM, bez nich ChaCha20-Poly1305, v TLS 1.3 aj TLS 1.2; s
    /// `-serverpref` rozhodne poradie servera (predvolene TLS_AES_256_GCM_SHA384) bez ohľadu na klienta, s
    /// `-serverpref -prioritize_chacha` (SSL_OP_PRIORITIZE_CHACHA) ChaCha20, len keď ju klient uvedie prvú. Spojenie
    /// prejde a dáta sa prenesú každou z nich.
    #[test]
    #[ignore = "rozhodca: program openssl – v CI `cargo test -p orchidea-siet -- --ignored`"]
    fn proti_openssl_poradie_klienta() {
        let d = std::env::temp_dir().join(format!("orchidea-tls-poradie-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        retaz_openssl(&d);
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let (overenie, _) =
            crate::x509::Overenie::nove(&[std::fs::read(d.join("koren.der")).unwrap()], teraz);
        let pripoj = |navyse: &[&str], list: &str, aes_hw: bool| {
            let (cert, kluc) = (format!("{list}.pem"), format!("{list}.key"));
            let mut args =
                vec!["-www", "-naccept", "1", "-cert", &cert, "-key", &kluc, "-cert_chain", "medzi.pem"];
            args.extend_from_slice(navyse);
            let (mut server, tcp, _vystup) = s_server_openssl(&d, &args, None);
            let v = nadviaz_s(tcp, "skuska.orchidea", &overenie, &mut urandom, aes_hw).map(|mut t| {
                t.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
                let mut odpoved = String::new();
                t.read_to_string(&mut odpoved).unwrap();
                let _ = t.zavri();
                (t.sada, odpoved)
            });
            let _ = server.kill();
            let _ = server.wait();
            v
        };
        let mut zle = Vec::new();
        for (navyse, list, hw, ocak) in [
            (&[][..], "list-ec", true, Sada::Aes128Gcm),
            (&[], "list-ec", false, Sada::Chacha20Poly1305),
            (&[], "list-rsa", true, Sada::Aes128Gcm),
            (&[], "list-rsa", false, Sada::Chacha20Poly1305),
            (&["-tls1_2"], "list-ec", true, Sada::EcdsaAes128Gcm),
            (&["-tls1_2"], "list-ec", false, Sada::EcdsaChacha20Poly1305),
            (&["-tls1_2"], "list-rsa", true, Sada::RsaAes128Gcm),
            (&["-tls1_2"], "list-rsa", false, Sada::RsaChacha20Poly1305),
            (&["-serverpref"], "list-ec", true, Sada::Aes256Gcm),
            (&["-serverpref"], "list-ec", false, Sada::Aes256Gcm),
            (&["-serverpref", "-prioritize_chacha"], "list-ec", true, Sada::Aes256Gcm),
            (&["-serverpref", "-prioritize_chacha"], "list-ec", false, Sada::Chacha20Poly1305),
        ] {
            let opis = format!("{navyse:?} {list} aes_hw={hw}");
            match pripoj(navyse, list, hw) {
                Ok((s, odpoved)) => {
                    println!("PORADIE {opis}: {}", s.meno());
                    if s != ocak || !odpoved.starts_with("HTTP/1.0 200 ok") {
                        zle.push(format!("{opis}: {} namiesto {}", s.meno(), ocak.meno()));
                    }
                }
                Err(e) => zle.push(format!("{opis}: {e}")),
            }
        }
        let _ = std::fs::remove_dir_all(&d);
        assert!(zle.is_empty(), "{zle:#?}");
    }

    #[test]
    fn server_hello_odmietnutia() {
        let relacia = [5u8; 32];
        let zostav = |random: &[u8; 32], sada: u16, verzia: Option<u16>| {
            let mut t = 0x0303u16.to_be_bytes().to_vec();
            t.extend_from_slice(random);
            t.push(32);
            t.extend_from_slice(&relacia);
            t.extend_from_slice(&sada.to_be_bytes());
            t.push(0);
            let mut r = Vec::new();
            if let Some(v) = verzia {
                rozsirenie(&mut r, ROZ_SUPPORTED_VERSIONS, &v.to_be_bytes());
            }
            let mut ks = SKUPINA_X25519.to_be_bytes().to_vec();
            s_dlzkou2(&mut ks, &[9; 32]);
            rozsirenie(&mut r, ROZ_KEY_SHARE, &ks);
            s_dlzkou2(&mut t, &r);
            t
        };
        let x = SKUPINA_X25519;
        assert!(precitaj_server_hello(&zostav(&[1; 32], 0x1303, Some(TLS13)), &relacia, x).is_ok());
        // HelloRetryRequest sa rozoberá osobitne (precitaj_hrr) – ako ServerHello je chybou
        assert!(matches!(
            precitaj_server_hello(&zostav(&HRR, 0x1303, Some(TLS13)), &relacia, x),
            Err(Chyba::Protokol(_))
        ));
        // podiel kľúča inej skupiny, než pre ktorú klient poslal svoj (4.2.8)
        assert!(matches!(
            precitaj_server_hello(&zostav(&[1; 32], 0x1303, Some(TLS13)), &relacia, SKUPINA_SECP256R1),
            Err(Chyba::Protokol(_))
        ));
        assert!(matches!(
            precitaj_server_hello(&zostav(&[1; 32], 0x1303, None), &relacia, x),
            Err(Chyba::Nezhoda(_))
        ));
        assert!(matches!(
            precitaj_server_hello(&zostav(&[1; 32], 0xc02f, Some(TLS13)), &relacia, x),
            Err(Chyba::Protokol(_))
        ));
        assert!(matches!(
            precitaj_server_hello(&zostav(&[1; 32], 0x1303, Some(TLS13)), &[6; 32], x),
            Err(Chyba::Protokol(_))
        ));
    }

    // ---- HelloRetryRequest, secp256r1 a secp384r1 (RFC 8446 4.1.4, 4.2.8, 4.4.1, D.4) ----

    /// Telo HelloRetryRequest s danými rozšíreniami (RFC 8446 4.1.3, 4.1.4).
    fn hrr_telo(relacia: &[u8], sada: u16, rozsirenia: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut t = 0x0303u16.to_be_bytes().to_vec();
        t.extend_from_slice(&HRR);
        t.push(relacia.len() as u8);
        t.extend_from_slice(relacia);
        t.extend_from_slice(&sada.to_be_bytes());
        t.push(0);
        let mut r = Vec::new();
        for (typ, d) in rozsirenia {
            rozsirenie(&mut r, *typ, d);
        }
        s_dlzkou2(&mut t, &r);
        t
    }

    /// Správa HelloRetryRequest: supported_versions, [key_share so skupinou], [cookie].
    fn hrr_sprava(relacia: &[u8], sada: u16, skupina: Option<u16>, cookie: Option<&[u8]>) -> Vec<u8> {
        let mut r = vec![(ROZ_SUPPORTED_VERSIONS, TLS13.to_be_bytes().to_vec())];
        if let Some(g) = skupina {
            r.push((ROZ_KEY_SHARE, g.to_be_bytes().to_vec()));
        }
        if let Some(c) = cookie {
            let mut d = Vec::new();
            s_dlzkou2(&mut d, c);
            r.push((ROZ_COOKIE, d));
        }
        sprava_vymeny(SERVER_HELLO, &hrr_telo(relacia, sada, &r))
    }

    #[test]
    fn hrr_rozbor() {
        let rel = [5u8; 32];
        let sv = (ROZ_SUPPORTED_VERSIONS, vec![3, 4]);
        let ks = |g: u16| (ROZ_KEY_SHARE, g.to_be_bytes().to_vec());
        let ck = (ROZ_COOKIE, vec![0, 3, 1, 2, 3]);
        let x = SKUPINA_X25519;
        let hrr = |sada: u16, r: &[(u16, Vec<u8>)]| precitaj_hrr(&hrr_telo(&rel, sada, r), &rel, x);
        assert_eq!(
            hrr(0x1302, &[sv.clone(), ks(SKUPINA_SECP256R1), ck.clone()]),
            Ok(HelloRetry {
                sada: Sada::Aes256Gcm,
                skupina: Some(SKUPINA_SECP256R1),
                cookie: Some(vec![1, 2, 3])
            })
        );
        assert_eq!(
            hrr(0x1303, &[sv.clone(), ck.clone()]),
            Ok(HelloRetry { sada: Sada::Chacha20Poly1305, skupina: None, cookie: Some(vec![1, 2, 3]) }),
            "len cookie – podiel X25519 ostáva"
        );
        let kod = |v: Result<HelloRetry, (u8, &str)>| v.map(|_| ()).map_err(|(k, _)| k);
        assert_eq!(
            hrr(0x1301, &[sv.clone(), ks(SKUPINA_SECP384R1)]),
            Ok(HelloRetry { sada: Sada::Aes128Gcm, skupina: Some(SKUPINA_SECP384R1), cookie: None }),
            "secp384r1"
        );
        let ip = Err(UPOZ_ILLEGAL_PARAMETER);
        assert_eq!(kod(hrr(0x1301, &[sv.clone(), ks(0x0019)])), ip, "secp521r1 nie je v ponuke");
        assert_eq!(kod(hrr(0x1301, &[sv.clone(), ks(x)])), ip, "X25519 už server má");
        assert_eq!(kod(hrr(0x1301, std::slice::from_ref(&sv))), ip, "HRR bez zmeny ClientHello");
        assert_eq!(kod(hrr(0x1301, &[ks(SKUPINA_SECP256R1)])), ip, "bez supported_versions");
        assert_eq!(kod(hrr(0x1301, &[(ROZ_SUPPORTED_VERSIONS, vec![3, 3]), ks(0x17)])), ip, "TLS 1.2");
        assert_eq!(kod(hrr(0xc02f, &[sv.clone(), ks(0x17)])), ip, "sada mimo ponuky");
        assert_eq!(kod(hrr(0x1301, &[sv.clone(), ks(0x17), ks(0x17)])), ip, "rozšírenie dvakrát");
        assert_eq!(
            kod(hrr(0x1301, &[sv.clone(), ks(0x17), (ROZ_ALPN, vec![])])),
            Err(UPOZ_UNSUPPORTED_EXTENSION),
            "ALPN v HRR"
        );
        assert_eq!(
            kod(hrr(0x1301, &[sv.clone(), (ROZ_COOKIE, vec![0, 0])])),
            Err(UPOZ_DECODE_ERROR),
            "prázdne cookie"
        );
        assert_eq!(
            kod(hrr(0x1301, &[sv.clone(), (ROZ_KEY_SHARE, vec![0])])),
            Err(UPOZ_DECODE_ERROR),
            "skrátené"
        );
        let mut dlhy = ks(0x17);
        dlhy.1.push(0);
        assert_eq!(kod(hrr(0x1301, &[sv.clone(), dlhy])), Err(UPOZ_DECODE_ERROR), "key_share dlhší");
        // iná relácia
        let t = hrr_telo(&[6; 32], 0x1301, &[sv.clone(), ks(0x17)]);
        assert_eq!(kod(precitaj_hrr(&t, &rel, x)), ip);
        // skrátené telo
        let t = hrr_telo(&rel, 0x1301, &[sv, ks(0x17)]);
        assert_eq!(kod(precitaj_hrr(&t[..t.len() - 1], &rel, x)), Err(UPOZ_DECODE_ERROR));
    }

    /// Druhý ClientHello: rovnaký ako prvý okrem key_share (P-256 65 B, P-384 97 B) a pridaného cookie.
    #[test]
    fn client_hello_po_hrr() {
        let ch1 = client_hello("example.com", &[1; 32], &[2; 32], &[3; 32]);
        let hw = aes_v_hardveri();
        let q = p256::verejny_kluc(&p256::tajny_kluc(&[9; 40]));
        let ch2 =
            client_hello_s("example.com", &[1; 32], &[2; 32], SKUPINA_SECP256R1, &q, Some(b"cookie"), hw);
        let (a, b) = (rozober_ch(&ch1), rozober_ch(&ch2));
        assert_eq!(a.hlava, b.hlava);
        let typy: Vec<u16> = b.rozsirenia.iter().map(|(t, _)| *t).collect();
        // za key_share rozšírenia TLS 1.2 (ec_point_formats, extended_master_secret, renegotiation_info)
        assert_eq!(typy, [0, 10, 13, 16, 43, 44, 51, 11, 23, 0xff01]);
        assert_eq!(b.rozsirenia[5].1, [0, 6, b'c', b'o', b'o', b'k', b'i', b'e']);
        assert_eq!(podiel(&b.rozsirenia), (SKUPINA_SECP256R1, q.to_vec()));
        assert_eq!(&b.rozsirenia[6].1[..6], &[0, 69, 0x00, 0x17, 0, 65]);
        for i in [0, 1, 2, 3, 4] {
            assert_eq!(a.rozsirenia[i], b.rozsirenia[i]);
        }
        for i in [7, 8, 9] {
            assert_eq!(a.rozsirenia[i - 1], b.rozsirenia[i]);
        }
        // P-384: podiel 97 B, inak to isté
        let q = p384::verejny_kluc(&p384::tajny_kluc(&[9; 56]));
        let ch2 = client_hello_s("example.com", &[1; 32], &[2; 32], SKUPINA_SECP384R1, &q, None, hw);
        let c = rozober_ch(&ch2);
        assert_eq!(a.hlava, c.hlava);
        assert_eq!(podiel(&c.rozsirenia), (SKUPINA_SECP384R1, q.to_vec()));
        assert_eq!(&c.rozsirenia[5].1[..6], &[0, 101, 0x00, 0x18, 0, 97]);
        assert_eq!(c.rozsirenia.len(), a.rozsirenia.len());
        for i in [0, 1, 2, 3, 4, 6, 7, 8] {
            assert_eq!(a.rozsirenia[i], c.rozsirenia[i]);
        }
    }

    // ---- skúšobný server TLS 1.3 v pamäti: bez vlákien a siete (beží aj vo WebAssembly) ----

    /// Rozobratý ClientHello: hlava (verzia, náhoda, relácia, sady, kompresia), relácia a rozšírenia v poradí.
    struct RozobratyCh {
        hlava: Vec<u8>,
        relacia: Vec<u8>,
        rozsirenia: Vec<(u16, Vec<u8>)>,
    }

    fn rozober_ch(sprava: &[u8]) -> RozobratyCh {
        assert_eq!(sprava[0], CLIENT_HELLO);
        let mut c = Citac::novy(&sprava[4..]);
        c.u16().unwrap();
        c.bajty(32).unwrap();
        let relacia = c.vektor1().unwrap().to_vec();
        c.vektor2().unwrap();
        c.vektor1().unwrap();
        let hlava = sprava[4..4 + c.i].to_vec();
        let mut r = Citac::novy(c.vektor2().unwrap());
        assert!(c.koniec());
        let mut rozsirenia = Vec::new();
        while !r.koniec() {
            let t = r.u16().unwrap();
            rozsirenia.push((t, r.vektor2().unwrap().to_vec()));
        }
        RozobratyCh { hlava, relacia, rozsirenia }
    }

    /// Jediný podiel kľúča z key_share ClientHello: (skupina, kľúč).
    fn podiel(rozsirenia: &[(u16, Vec<u8>)]) -> (u16, Vec<u8>) {
        let d = &rozsirenia.iter().find(|(t, _)| *t == ROZ_KEY_SHARE).unwrap().1;
        let mut c = Citac::novy(d);
        let mut zoznam = Citac::novy(c.vektor2().unwrap());
        let g = zoznam.u16().unwrap();
        let k = zoznam.vektor2().unwrap().to_vec();
        assert!(c.koniec() && zoznam.koniec(), "jediný podiel kľúča");
        (g, k)
    }

    /// Overovač len pre skúšky: certifikát neoveruje; „podpis“ CertificateVerify je odtlačok prepisu, ako ho
    /// vypočítal server – porovná sa tak prepis klienta so serverom (aj message_hash po HelloRetryRequest).
    struct SkusobnyOverovac;

    impl Overovac for SkusobnyOverovac {
        fn over_retaz(&self, retaz: &[Vec<u8>], meno: &str) -> Result<VerejnyKluc, String> {
            assert_eq!((retaz, meno), (&[b"skusobny certifikat".to_vec()][..], "skuska.orchidea"));
            Ok(VerejnyKluc { algoritmus: Vec::new(), parametre: Vec::new(), kluc: Vec::new() })
        }
        fn over_podpis(
            &self,
            _: &VerejnyKluc,
            schema: u16,
            sprava: &[u8],
            podpis: &[u8],
        ) -> Result<(), String> {
            let mut ocak = vec![0x20u8; 64];
            ocak.extend_from_slice(b"TLS 1.3, server CertificateVerify\0");
            ocak.extend_from_slice(podpis);
            if schema == 0x0403 && sprava == ocak {
                Ok(())
            } else {
                Err("prepis klienta nesedí so serverom".into())
            }
        }
    }

    /// Správanie skúšobného servera.
    #[derive(Clone, Default)]
    struct Scenar {
        /// HelloRetryRequest na prvý ClientHello: sada, skupina (key_share), cookie
        hrr: Option<(u16, Option<u16>, Option<Vec<u8>>)>,
        /// na druhý ClientHello ešte jeden HelloRetryRequest
        druhy_hrr: bool,
        /// sada v ServerHello (inak sada z HelloRetryRequest, bez neho TLS_AES_128_GCM_SHA256)
        sada_sh: Option<u16>,
        /// za ServerHello nešifrovaný HelloRetryRequest
        hrr_po_sh: bool,
        /// pokazený verejný kľúč servera (bod mimo krivky)
        zly_kluc: bool,
        /// ServerHello bez supported_versions (TLS 1.2) – po HelloRetryRequest zakázaný (4.1.4)
        tls12_po_hrr: bool,
        /// H123: bez HelloRetryRequest prvá sada TLS 1.3 z ponuky klienta (server rešpektuje poradie klienta)
        podla_klienta: bool,
        /// **H158:** zašifrované správy servera (EncryptedExtensions, Certificate, CertificateVerify, Finished)
        /// v záznamoch po toľko bajtov – správa rozdelená cez záznamy a viac správ v jednom zázname (RFC 8446 5.1)
        po_kusoch: Option<usize>,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Stav {
        ClientHello1,
        ClientHello2,
        Finished,
        Data,
        Koniec,
    }

    /// Server TLS 1.3 len pre skúšky: klient zapisuje do `od_klienta`; keď chce čítať, server spracuje celé záznamy
    /// a pripraví odpoveď. Kontroluje tvar druhého ClientHello, miesto CCS a Finished klienta.
    struct SkusobnyServer {
        scenar: Scenar,
        od_klienta: Vec<u8>,
        ku_klientovi: Vec<u8>,
        precitane: usize,
        /// typy záznamov od klienta v poradí (miesto CCS)
        zaznamy: Vec<u8>,
        /// upozornenie, ktorým klient výmenu zrušil
        upozornenie: Option<u8>,
        stav: Stav,
        ch1: Vec<u8>,
        /// správy výmeny v prepise (bajty)
        prepis: Vec<u8>,
        hash: Hash,
        c_hs: Vec<u8>,
        citanie: Option<Smer>,
        zapis: Option<Smer>,
        aplikacne: Option<(Smer, Smer)>,
    }

    impl SkusobnyServer {
        fn novy(scenar: Scenar) -> SkusobnyServer {
            SkusobnyServer {
                scenar,
                od_klienta: Vec::new(),
                ku_klientovi: Vec::new(),
                precitane: 0,
                zaznamy: Vec::new(),
                upozornenie: None,
                stav: Stav::ClientHello1,
                ch1: Vec::new(),
                prepis: Vec::new(),
                hash: Hash::S256,
                c_hs: Vec::new(),
                citanie: None,
                zapis: None,
                aplikacne: None,
            }
        }

        fn posli(&mut self, typ: u8, obsah: &[u8]) {
            self.ku_klientovi.extend_from_slice(&[typ, 3, 3, (obsah.len() >> 8) as u8, obsah.len() as u8]);
            self.ku_klientovi.extend_from_slice(obsah);
        }

        /// Spracuje všetky celé záznamy od klienta.
        fn spracuj(&mut self) {
            while self.od_klienta.len() >= 5 {
                let n = u16::from_be_bytes([self.od_klienta[3], self.od_klienta[4]]) as usize;
                if self.od_klienta.len() < 5 + n {
                    break;
                }
                let z: Vec<u8> = self.od_klienta.drain(..5 + n).collect();
                let (typ, h, telo) = (z[0], <[u8; 5]>::try_from(&z[..5]).unwrap(), &z[5..]);
                self.zaznamy.push(typ);
                match (typ, self.stav) {
                    (ZAZNAM_UPOZORNENIE, _) => {
                        assert_eq!(telo[0], 2, "fatálne upozornenie");
                        self.upozornenie = Some(telo[1]);
                        self.stav = Stav::Koniec;
                    }
                    (ZAZNAM_CCS, _) => assert_eq!(telo, [1]),
                    (ZAZNAM_VYMENA, Stav::ClientHello1) => self.client_hello1(telo),
                    (ZAZNAM_VYMENA, Stav::ClientHello2) => self.client_hello2(telo),
                    (ZAZNAM_DATA, Stav::Finished | Stav::Data) => self.sifrovany(&h, telo),
                    (t, s) => panic!("server: záznam typu {t} v stave {s:?}"),
                }
            }
        }

        fn client_hello1(&mut self, sprava: &[u8]) {
            let ch = rozober_ch(sprava);
            let skupiny = &ch.rozsirenia.iter().find(|(t, _)| *t == ROZ_SUPPORTED_GROUPS).unwrap().1;
            assert_eq!(skupiny, &[0, 6, 0x00, 0x1d, 0x00, 0x17, 0x00, 0x18], "ponuka X25519, P-256, P-384");
            let (g, k) = podiel(&ch.rozsirenia);
            assert_eq!((g, k.len()), (SKUPINA_X25519, 32), "prvý ClientHello: podiel len X25519");
            self.ch1 = sprava.to_vec();
            match self.scenar.hrr.clone() {
                Some((sada, skupina, cookie)) => {
                    let h = Sada::z(sada).map_or(Hash::S256, Sada::hash);
                    let hrr = hrr_sprava(&ch.relacia, sada, skupina, cookie.as_deref());
                    // prepis podľa 4.4.1: message_hash ‖ 00 00 Hash.length ‖ Hash(ClientHello1), HRR
                    self.prepis = vec![MESSAGE_HASH, 0, 0, h.dlzka() as u8];
                    self.prepis.extend(h.z(sprava));
                    self.prepis.extend(&hrr);
                    self.posli(ZAZNAM_VYMENA, &hrr);
                    // server posiela CCS hneď po prvej správe výmeny (D.4) – klient ho zahodí
                    self.posli(ZAZNAM_CCS, &[1]);
                    self.stav = Stav::ClientHello2;
                }
                None => {
                    self.prepis = sprava.to_vec();
                    let sada = if self.scenar.podla_klienta {
                        sady_ch(sprava).into_iter().find(|s| s >> 8 == 0x13).unwrap()
                    } else {
                        0x1301
                    };
                    self.server_hello(g, &k, sada);
                }
            }
        }

        fn client_hello2(&mut self, sprava: &[u8]) {
            assert_eq!(
                self.zaznamy,
                [ZAZNAM_VYMENA, ZAZNAM_CCS, ZAZNAM_VYMENA],
                "jediný CCS hneď pred druhým ClientHello (D.4)"
            );
            let (sada, skupina, cookie) = self.scenar.hrr.clone().unwrap();
            let (ch1, ch2) = (rozober_ch(&self.ch1), rozober_ch(sprava));
            assert_eq!(ch1.hlava, ch2.hlava, "náhoda, relácia a sady bez zmeny (4.1.2)");
            let (g, k) = podiel(&ch2.rozsirenia);
            match skupina {
                Some(s) => assert_eq!(g, s, "podiel pre skupinu z HelloRetryRequest"),
                None => {
                    assert_eq!((g, k.clone()), podiel(&ch1.rozsirenia), "bez key_share v HRR ten istý podiel")
                }
            }
            if g == SKUPINA_SECP256R1 {
                assert_eq!((k.len(), k[0]), (65, 4), "nekomprimovaný bod P-256");
            }
            if g == SKUPINA_SECP384R1 {
                assert_eq!((k.len(), k[0]), (97, 4), "nekomprimovaný bod P-384");
            }
            // okrem key_share a cookie tie isté rozšírenia v tom istom poradí
            let ks2 = ch2.rozsirenia.iter().find(|(t, _)| *t == ROZ_KEY_SHARE).unwrap().1.clone();
            let mut ocak = ch1.rozsirenia.clone();
            for (t, d) in ocak.iter_mut() {
                if *t == ROZ_KEY_SHARE {
                    *d = ks2.clone();
                }
            }
            let bez_cookie: Vec<_> =
                ch2.rozsirenia.iter().filter(|(t, _)| *t != ROZ_COOKIE).cloned().collect();
            assert_eq!(bez_cookie, ocak, "rozšírenia druhého ClientHello");
            let cookie2 = ch2.rozsirenia.iter().find(|(t, _)| *t == ROZ_COOKIE).map(|(_, d)| d.clone());
            let cookie_ocak = cookie.map(|c| {
                let mut d = Vec::new();
                s_dlzkou2(&mut d, &c);
                d
            });
            assert_eq!(cookie2, cookie_ocak, "cookie vrátené bez zmeny (4.2.2)");
            self.prepis.extend(sprava);
            if self.scenar.druhy_hrr {
                let hrr = hrr_sprava(&ch2.relacia, sada, skupina, None);
                self.posli(ZAZNAM_VYMENA, &hrr);
                self.stav = Stav::Koniec;
                return;
            }
            self.server_hello(g, &k, self.scenar.sada_sh.unwrap_or(sada));
        }

        fn server_hello(&mut self, skupina: u16, kluc_klienta: &[u8], sada_kod: u16) {
            let (mut verejny, spolocne) = match skupina {
                SKUPINA_SECP256R1 => {
                    let d = p256::tajny_kluc(&[0x37; 40]);
                    let s = p256::spolocne_tajomstvo(&d, kluc_klienta).unwrap().to_vec();
                    (p256::verejny_kluc(&d).to_vec(), s)
                }
                SKUPINA_SECP384R1 => {
                    let d = p384::tajny_kluc(&[0x38; 56]);
                    let s = p384::spolocne_tajomstvo(&d, kluc_klienta).unwrap().to_vec();
                    (p384::verejny_kluc(&d).to_vec(), s)
                }
                _ => {
                    let t = [0x42u8; 32];
                    let k: [u8; 32] = kluc_klienta.try_into().unwrap();
                    let s = sklenik_korene::spolocne_tajomstvo(&t, &k).unwrap().to_vec();
                    (sklenik_korene::verejny_kluc(&t).to_vec(), s)
                }
            };
            if self.scenar.zly_kluc {
                let i = verejny.len() - 1;
                verejny[i] ^= 1;
            }
            let relacia = rozober_ch(&self.ch1).relacia;
            let mut t = 0x0303u16.to_be_bytes().to_vec();
            t.extend_from_slice(&[0x55; 32]);
            t.push(32);
            t.extend_from_slice(&relacia);
            t.extend_from_slice(&sada_kod.to_be_bytes());
            t.push(0);
            let mut r = Vec::new();
            if !self.scenar.tls12_po_hrr {
                rozsirenie(&mut r, ROZ_SUPPORTED_VERSIONS, &TLS13.to_be_bytes());
            }
            let mut ks = skupina.to_be_bytes().to_vec();
            s_dlzkou2(&mut ks, &verejny);
            rozsirenie(&mut r, ROZ_KEY_SHARE, &ks);
            s_dlzkou2(&mut t, &r);
            let sh = sprava_vymeny(SERVER_HELLO, &t);
            self.posli(ZAZNAM_VYMENA, &sh);
            if self.scenar.hrr.is_none() {
                self.posli(ZAZNAM_CCS, &[1]);
            }
            if self.scenar.tls12_po_hrr {
                self.stav = Stav::Koniec;
                return;
            }
            if self.scenar.hrr_po_sh {
                let hrr = hrr_sprava(&relacia, sada_kod, Some(SKUPINA_SECP256R1), None);
                self.posli(ZAZNAM_VYMENA, &hrr);
                self.stav = Stav::Koniec;
                return;
            }
            let sada = Sada::z(sada_kod).unwrap();
            let h = sada.hash();
            self.prepis.extend(&sh);
            let rozvrh = Rozvrh::novy(h, &spolocne);
            let o = h.z(&self.prepis);
            let c_hs = h.odvod(&rozvrh.vymena, "c hs traffic", &o);
            let s_hs = h.odvod(&rozvrh.vymena, "s hs traffic", &o);
            let mut zapis = Smer::z_tajomstva(sada, s_hs.clone());
            // EncryptedExtensions (prázdne) a Certificate v jednom zázname
            let ee = sprava_vymeny(ENCRYPTED_EXTENSIONS, &[0, 0]);
            let certifikat = b"skusobny certifikat";
            let mut polozka = vec![0, 0, certifikat.len() as u8];
            polozka.extend_from_slice(certifikat);
            polozka.extend_from_slice(&[0, 0]);
            let mut c = vec![0u8, 0, 0, polozka.len() as u8];
            c.extend(polozka);
            let cert = sprava_vymeny(CERTIFICATE, &c);
            self.prepis.extend(&ee);
            self.prepis.extend(&cert);
            let prvy = [ee, cert].concat();
            // CertificateVerify („podpis“ = odtlačok prepisu) a Finished v druhom zázname
            let mut cv = 0x0403u16.to_be_bytes().to_vec();
            s_dlzkou2(&mut cv, &h.z(&self.prepis));
            let cv = sprava_vymeny(CERTIFICATE_VERIFY, &cv);
            self.prepis.extend(&cv);
            let kluc = h.menovka(&s_hs, "finished", &[], h.dlzka());
            let fin = sprava_vymeny(FINISHED, &h.hmac(&kluc, &h.z(&self.prepis)));
            self.prepis.extend(&fin);
            let druhy = [cv, fin].concat();
            match self.scenar.po_kusoch {
                Some(n) => {
                    for kus in [prvy, druhy].concat().chunks(n) {
                        let z = zapis.zasifruj(ZAZNAM_VYMENA, kus);
                        self.ku_klientovi.extend(z);
                    }
                }
                None => {
                    for zaznam in [prvy, druhy] {
                        let z = zapis.zasifruj(ZAZNAM_VYMENA, &zaznam);
                        self.ku_klientovi.extend(z);
                    }
                }
            }
            let o = h.z(&self.prepis);
            let hlavne = rozvrh.hlavne();
            self.aplikacne = Some((
                Smer::z_tajomstva(sada, h.odvod(&hlavne, "c ap traffic", &o)),
                Smer::z_tajomstva(sada, h.odvod(&hlavne, "s ap traffic", &o)),
            ));
            self.citanie = Some(Smer::z_tajomstva(sada, c_hs.clone()));
            self.c_hs = c_hs;
            self.hash = h;
            self.stav = Stav::Finished;
        }

        fn sifrovany(&mut self, h: &[u8; 5], telo: &[u8]) {
            let (typ, obsah) = self.citanie.as_mut().unwrap().desifruj(h, telo).unwrap();
            if self.stav == Stav::Finished {
                assert_eq!(typ, ZAZNAM_VYMENA);
                let hs = self.hash;
                let kluc = hs.menovka(&self.c_hs, "finished", &[], hs.dlzka());
                let ocak = sprava_vymeny(FINISHED, &hs.hmac(&kluc, &hs.z(&self.prepis)));
                assert_eq!(obsah, ocak, "Finished klienta");
                let (c, s) = self.aplikacne.take().unwrap();
                (self.citanie, self.zapis) = (Some(c), Some(s));
                self.stav = Stav::Data;
            } else if typ == ZAZNAM_UPOZORNENIE {
                self.stav = Stav::Koniec;
            } else {
                assert_eq!(typ, ZAZNAM_DATA);
                let z = self.zapis.as_mut().unwrap().zasifruj(ZAZNAM_DATA, &obsah.to_ascii_uppercase());
                self.ku_klientovi.extend(z);
            }
        }
    }

    impl Read for SkusobnyServer {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.precitane >= self.ku_klientovi.len() {
                self.ku_klientovi.clear();
                self.precitane = 0;
                self.spracuj();
            }
            let n = buf.len().min(self.ku_klientovi.len() - self.precitane);
            buf[..n].copy_from_slice(&self.ku_klientovi[self.precitane..self.precitane + n]);
            self.precitane += n;
            Ok(n)
        }
    }

    impl Write for SkusobnyServer {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.od_klienta.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Výsledok výmeny so skúšobným serverom: dohodnutá sada a odpoveď servera.
    type Vysledok = Result<(Sada, Vec<u8>), Chyba>;

    /// Výmena so skúšobným serverom a „ahoj“ → „AHOJ“; vráti výsledok a server na kontrolu.
    fn so_serverom(scenar: Scenar) -> (Vysledok, SkusobnyServer) {
        let (v, server, _) = so_serverom_nahoda(scenar);
        (v, server)
    }

    /// Ako [`so_serverom`], navyše počet bajtov náhody, ktoré klient žiadal.
    fn so_serverom_nahoda(scenar: Scenar) -> (Vysledok, SkusobnyServer, usize) {
        so_serverom_hw(scenar, aes_v_hardveri())
    }

    /// Ako [`so_serverom_nahoda`], poradie ponuky sád podľa `aes_hw` (H123).
    fn so_serverom_hw(scenar: Scenar, aes_hw: bool) -> (Vysledok, SkusobnyServer, usize) {
        let mut server = SkusobnyServer::novy(scenar);
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut pouzite = 0;
        let mut nahoda = |b: &mut [u8]| {
            pouzite += b.len();
            for v in b.iter_mut() {
                x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                *v = (x >> 56) as u8;
            }
        };
        let v =
            nadviaz_s(&mut server, "skuska.orchidea", &SkusobnyOverovac, &mut nahoda, aes_hw).map(|mut t| {
                t.write_all(b"ahoj").unwrap();
                let mut b = [0u8; 4];
                t.read_exact(&mut b).unwrap();
                (t.sada, b.to_vec())
            });
        server.spracuj();
        (v, server, pouzite)
    }

    const V: u8 = ZAZNAM_VYMENA;
    const D: u8 = ZAZNAM_DATA;
    const C: u8 = ZAZNAM_CCS;

    /// H115: ServerHello s dĺžkou 16 MiB sa nezbiera do pamäte – chyba hneď po hlavičke správy.
    #[test]
    fn server_hello_dlzka_obmedzena() {
        let mut z = zaznam_vymeny(&[SERVER_HELLO, 0xff, 0xff, 0xff, 3, 3], 0x0303);
        z.extend(std::iter::repeat_n(0u8, 1000));
        let e = citaj_server_hello_spravu(&mut &z[..]).unwrap_err();
        assert!(matches!(e, Chyba::Protokol(t) if t.contains("príliš dlhý")), "{e}");
        // obyčajný ServerHello v dvoch záznamoch prejde
        let sprava = sprava_vymeny(SERVER_HELLO, &[1u8; 70]);
        let z = [zaznam_vymeny(&sprava[..30], 0x0303), zaznam_vymeny(&sprava[30..], 0x0303)].concat();
        let (s, zvysok) = citaj_server_hello_spravu(&mut &z[..]).unwrap();
        assert_eq!((s, zvysok.len()), (sprava, 0));
    }

    /// H115 (nález H113): koniec prúdu bez close_notify si spojenie zapamätá ([`Tls::bez_close_notify`] – telo
    /// HTTP do konca spojenia je potom neúplné); po close_notify nie. Ukončené spojenie nejde do bazéna.
    #[test]
    fn koniec_bez_close_notify() {
        for close_notify in [false, true] {
            let mut server = SkusobnyServer::novy(Scenar::default());
            let mut x = 0x2545_f491_4f6c_dd1du64;
            let mut nahoda = |b: &mut [u8]| {
                for v in b.iter_mut() {
                    x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    *v = (x >> 56) as u8;
                }
            };
            let mut t = nadviaz(&mut server, "skuska.orchidea", &SkusobnyOverovac, &mut nahoda).unwrap();
            t.write_all(b"ahoj").unwrap();
            let mut b = [0u8; 4];
            t.read_exact(&mut b).unwrap();
            assert!(!t.bez_close_notify() && t.bez_zvysku());
            if close_notify {
                let z = t.prud.zapis.as_mut().unwrap().zasifruj(ZAZNAM_UPOZORNENIE, &[1, 0]);
                t.prud.ku_klientovi.extend(z);
            }
            assert_eq!(t.read(&mut b).unwrap(), 0, "koniec");
            assert_eq!(t.bez_close_notify(), !close_notify, "close_notify {close_notify}");
            assert!(!t.bez_zvysku(), "ukončené spojenie do bazéna nejde");
        }
    }

    #[test]
    fn bez_hrr_x25519() {
        let (v, server) = so_serverom(Scenar::default());
        assert_eq!(v.unwrap(), (Sada::Aes128Gcm, b"AHOJ".to_vec()));
        // CCS (D.4) pred druhým letom klienta
        assert_eq!(server.zaznamy, [V, C, D, D]);
    }

    /// H123: server, ktorý rešpektuje poradie klienta, dostane s inštrukciami AES sadu TLS_AES_128_GCM_SHA256, bez
    /// nich TLS_CHACHA20_POLY1305_SHA256 – výmena aj dáta prejdú oboma (miestny skúšobný server v pamäti).
    #[test]
    fn server_podla_poradia_klienta() {
        for (hw, ocak) in [(true, Sada::Aes128Gcm), (false, Sada::Chacha20Poly1305)] {
            let (v, server, _) = so_serverom_hw(Scenar { podla_klienta: true, ..Default::default() }, hw);
            assert_eq!(v.unwrap(), (ocak, b"AHOJ".to_vec()), "aes_hw={hw}");
            assert_eq!(server.zaznamy, [V, C, D, D]);
        }
    }

    /// HelloRetryRequest so secp256r1 a cookie pre všetky sady (SHA-256 aj SHA-384 v message_hash).
    #[test]
    fn hrr_secp256r1_s_cookie() {
        for sada in [0x1301u16, 0x1302, 0x1303] {
            let scenar = Scenar {
                hrr: Some((sada, Some(SKUPINA_SECP256R1), Some(b"cookie servera".to_vec()))),
                ..Default::default()
            };
            let (v, server) = so_serverom(scenar);
            let (s, odpoved) = v.unwrap_or_else(|e| panic!("0x{sada:04x}: {e}"));
            assert_eq!((s as u16, odpoved.as_slice()), (sada, &b"AHOJ"[..]));
            // jediný CCS hneď pred druhým ClientHello; Finished a dáta už bez CCS
            assert_eq!(server.zaznamy, [V, C, V, D, D], "0x{sada:04x}");
            assert_eq!(server.upozornenie, None);
        }
        // bez cookie
        let scenar = Scenar { hrr: Some((0x1303, Some(SKUPINA_SECP256R1), None)), ..Default::default() };
        assert_eq!(so_serverom(scenar).0.unwrap(), (Sada::Chacha20Poly1305, b"AHOJ".to_vec()));
    }

    /// HelloRetryRequest so secp384r1 (s cookie aj bez neho) pre všetky sady; náhoda presne 96 + 56 B – najhoršia
    /// cesta, ktorú pokryje `NAHODA_NAJVIAC` (HTTPS ju načíta z jadra vopred).
    #[test]
    fn hrr_secp384r1() {
        for (sada, cookie) in
            [(0x1301u16, Some(b"cookie P-384".to_vec())), (0x1302, None), (0x1303, Some(vec![9]))]
        {
            let scenar = Scenar { hrr: Some((sada, Some(SKUPINA_SECP384R1), cookie)), ..Default::default() };
            let (v, server, nahoda) = so_serverom_nahoda(scenar);
            let (s, odpoved) = v.unwrap_or_else(|e| panic!("0x{sada:04x}: {e}"));
            assert_eq!((s as u16, odpoved.as_slice()), (sada, &b"AHOJ"[..]));
            assert_eq!(server.zaznamy, [V, C, V, D, D], "0x{sada:04x}");
            assert_eq!(server.upozornenie, None);
            assert_eq!(nahoda, 96 + 56, "0x{sada:04x}: náhoda");
            assert_eq!(nahoda, NAHODA_NAJVIAC);
        }
        // pre porovnanie: bez HRR 96 B, HRR so secp256r1 96 + 40 B
        assert_eq!(so_serverom_nahoda(Scenar::default()).2, 96);
        let scenar = Scenar { hrr: Some((0x1301, Some(SKUPINA_SECP256R1), None)), ..Default::default() };
        assert_eq!(so_serverom_nahoda(scenar).2, 96 + 40);
    }

    /// **H158 (CI 9. 12.):** po HelloRetryRequest (secp256r1, secp384r1, každá sada) prídu zašifrované správy servera
    /// rozdelené do záznamov po 1, 2, 3, 7, 17 a 50 B (Certificate cez viac záznamov, koniec jednej a začiatok ďalšej
    /// správy v tom istom zázname) aj všetky v jednom zázname – klient ich poskladá a výmena prejde rovnako; prepis
    /// (CertificateVerify, Finished) sedí. Bez HelloRetryRequest to isté. Kód skladania správ bol v poriadku (CI chybu
    /// spôsobil cudzí server na porte skúšky – [`s_server_openssl`]); toto je jeho skúška bez rozhodcu.
    #[test]
    fn h158_spravy_servera_cez_zaznamy_po_hrr() {
        for hrr in [Some(SKUPINA_SECP256R1), Some(SKUPINA_SECP384R1), None] {
            // bez HelloRetryRequest skúšobný server volí TLS_AES_128_GCM_SHA256
            let sady = if hrr.is_some() { &[0x1301u16, 0x1302, 0x1303][..] } else { &[0x1301][..] };
            for &sada in sady {
                for n in [1usize, 2, 3, 7, 17, 50, 4096] {
                    let scenar = Scenar {
                        hrr: hrr.map(|g| (sada, Some(g), Some(b"cookie".to_vec()))),
                        sada_sh: Some(sada),
                        po_kusoch: Some(n),
                        ..Default::default()
                    };
                    let (v, server) = so_serverom(scenar);
                    let (s, odpoved) = v.unwrap_or_else(|e| panic!("{hrr:?} 0x{sada:04x} po {n} B: {e}"));
                    assert_eq!((s as u16, odpoved.as_slice()), (sada, &b"AHOJ"[..]), "{hrr:?} po {n} B");
                    assert_eq!(server.upozornenie, None, "{hrr:?} 0x{sada:04x} po {n} B");
                }
            }
        }
    }

    /// Zdroj náhody so samými nulami pre tajný kľúč P-384 (aj P-256) po HelloRetryRequest → spojenie sa nenadviaže.
    #[test]
    fn hrr_nulova_nahoda() {
        for g in [SKUPINA_SECP256R1, SKUPINA_SECP384R1] {
            let mut server =
                SkusobnyServer::novy(Scenar { hrr: Some((0x1301, Some(g), None)), ..Default::default() });
            let mut kolo = 0;
            // prvých 96 B (ClientHello) nenulových, tajný kľúč krivky zo samých núl
            let mut nahoda = |b: &mut [u8]| {
                kolo += 1;
                b.fill(if kolo <= 3 { 0x5a } else { 0 });
            };
            let v = nadviaz(&mut server, "skuska.orchidea", &SkusobnyOverovac, &mut nahoda);
            assert!(
                matches!(&v, Err(Chyba::Spojenie(e)) if e.to_string().contains("samé nuly")),
                "0x{g:04x}"
            );
        }
    }

    /// HelloRetryRequest len s cookie: druhý ClientHello s tým istým podielom X25519.
    #[test]
    fn hrr_len_cookie() {
        let scenar = Scenar { hrr: Some((0x1302, None, Some(vec![7; 300]))), ..Default::default() };
        let (v, server) = so_serverom(scenar);
        assert_eq!(v.unwrap(), (Sada::Aes256Gcm, b"AHOJ".to_vec()));
        assert_eq!(server.zaznamy, [V, C, V, D, D]);
    }

    /// Chybné HelloRetryRequest: klient zruší výmenu upozornením podľa RFC 8446.
    #[test]
    fn hrr_odmietnutia() {
        let (p, q) = (Some(SKUPINA_SECP256R1), Some(SKUPINA_SECP384R1));
        let pripady = [
            ("druhý HRR", Scenar { hrr: Some((0x1301, p, None)), druhy_hrr: true, ..Default::default() }, 10),
            ("secp521r1", Scenar { hrr: Some((0x1301, Some(0x0019), None)), ..Default::default() }, 47),
            (
                "X25519 znova",
                Scenar { hrr: Some((0x1301, Some(SKUPINA_X25519), None)), ..Default::default() },
                47,
            ),
            ("HRR bez zmeny", Scenar { hrr: Some((0x1301, None, None)), ..Default::default() }, 47),
            ("sada mimo ponuky", Scenar { hrr: Some((0x1304, p, None)), ..Default::default() }, 47),
            (
                "sada ServerHello ≠ HRR",
                Scenar { hrr: Some((0x1301, p, None)), sada_sh: Some(0x1303), ..Default::default() },
                47,
            ),
            (
                "bod P-256 mimo krivky",
                Scenar { hrr: Some((0x1301, p, None)), zly_kluc: true, ..Default::default() },
                47,
            ),
            (
                "bod P-384 mimo krivky",
                Scenar { hrr: Some((0x1302, q, None)), zly_kluc: true, ..Default::default() },
                47,
            ),
            (
                "TLS 1.2 po HRR",
                Scenar { hrr: Some((0x1301, p, None)), tls12_po_hrr: true, ..Default::default() },
                47,
            ),
            (
                "TLS 1.2 po HRR (P-384)",
                Scenar { hrr: Some((0x1301, q, None)), tls12_po_hrr: true, ..Default::default() },
                47,
            ),
        ];
        for (popis, scenar, kod) in pripady {
            let (v, server) = so_serverom(scenar);
            assert!(matches!(v, Err(Chyba::Protokol(_))), "{popis}: {v:?}");
            assert_eq!(server.upozornenie, Some(kod), "{popis}");
            assert_eq!(server.zaznamy.last(), Some(&ZAZNAM_UPOZORNENIE), "{popis}");
        }
    }

    /// HelloRetryRequest po ServerHello sa neprijme.
    #[test]
    fn hrr_po_server_hello() {
        let (v, _) = so_serverom(Scenar { hrr_po_sh: true, ..Default::default() });
        assert!(matches!(v, Err(Chyba::Protokol(_))), "{v:?}");
    }

    /// Záznamník bajtov, ktoré klient poslal (skúška proti openssl – bol druhý ClientHello?).
    struct Zaznamnik<S> {
        prud: S,
        zapisane: Vec<u8>,
    }

    impl<S: Read> Read for Zaznamnik<S> {
        fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
            self.prud.read(b)
        }
    }

    impl<S: Write> Write for Zaznamnik<S> {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            let n = self.prud.write(b)?;
            self.zapisane.extend_from_slice(&b[..n]);
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.prud.flush()
        }
    }

    /// Rozhodca openssl s_server `-groups P-256` a `-groups P-384`: náš podiel X25519 nepozná → HelloRetryRequest
    /// so secp256r1, resp. secp384r1, všetky sady. (Cookie overuje len skúšobný server v pamäti – `s_server
    /// -stateless` cez TCP výmenu nedokončí.)
    #[test]
    #[ignore = "rozhodca: program openssl – v CI `cargo test -p orchidea-siet -- --ignored`"]
    fn proti_openssl_hrr_secp256r1_secp384r1() {
        let d = std::env::temp_dir().join(format!("orchidea-tls-hrr-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        retaz_openssl(&d);
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let (overenie, _) =
            crate::x509::Overenie::nove(&[std::fs::read(d.join("koren.der")).unwrap()], teraz);
        // podiel kľúča v druhom ClientHello: skupina, dĺžka (65 alebo 97), nekomprimovaný bod
        let pripady = [("P-256", [0x00, 0x17, 0x00, 0x41, 0x04]), ("P-384", [0x00, 0x18, 0x00, 0x61, 0x04])];
        for ((krivka, podiel), sada) in pripady
            .into_iter()
            .flat_map(|k| [Sada::Chacha20Poly1305, Sada::Aes128Gcm, Sada::Aes256Gcm].map(|s| (k, s)))
        {
            let volby = ["-groups", krivka];
            let (mut server, tcp, _vystup) = s_server_openssl(
                &d,
                &["-tls1_3", "-www", "-naccept", "1", "-ciphersuites", sada.meno(), volby[0], volby[1]]
                    .into_iter()
                    .chain(["-cert", "list-ec.pem", "-key", "list-ec.key", "-cert_chain", "medzi.pem"])
                    .collect::<Vec<_>>(),
                None,
            );
            let prud = Zaznamnik { prud: tcp, zapisane: Vec::new() };
            let mut zasoba = crate::http::nahoda_jadra(NAHODA_NAJVIAC).unwrap().into_iter();
            let mut nahoda = |b: &mut [u8]| b.iter_mut().for_each(|x| *x = zasoba.next().unwrap_or(0));
            let v = nadviaz(prud, "skuska.orchidea", &overenie, &mut nahoda).map(|mut t| {
                t.write_all(b"GET / HTTP/1.0\r\n\r\n").unwrap();
                let mut odpoved = String::new();
                t.read_to_string(&mut odpoved).unwrap();
                let _ = t.zavri();
                (t.sada, odpoved, t.prud().zapisane.clone())
            });
            let _ = server.kill();
            let _ = server.wait();
            let (s, odpoved, zapisane) = v.unwrap_or_else(|e| panic!("{} {volby:?}: {e}", sada.meno()));
            assert_eq!(s, sada);
            assert!(odpoved.starts_with("HTTP/1.0 200 ok"), "{odpoved}");
            // druhý ClientHello (záznam 0x0303) hneď za jediným CCS – výmena išla cez HelloRetryRequest
            let ccs_ch2 = [ZAZNAM_CCS, 3, 3, 0, 1, 1, ZAZNAM_VYMENA, 3, 3];
            assert_eq!(zapisane.windows(6).filter(|w| *w == &ccs_ch2[..6]).count(), 1, "jediný CCS");
            assert!(zapisane.windows(9).any(|w| w == ccs_ch2), "{volby:?}: druhý ClientHello");
            assert!(zapisane.windows(5).any(|w| w == podiel), "{volby:?}: podiel kľúča {podiel:02x?}");
            println!("HTTPS HRR {} {volby:?}: v poriadku", sada.meno());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
