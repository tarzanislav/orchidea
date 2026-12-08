//! Klient TLS 1.2 – dokončenie výmeny, keď server na spoločný ClientHello zvolí TLS 1.2 (A, H2).
//!
//! Prečo: niektoré servery (domáci server médií S3 za neznámym sprostredkovateľom, servery IPTV pre LÝRU) vedia
//! len TLS 1.2. Klient je aj tak prísny:
//! - **jeden ClientHello** pre obe verzie (RFC 8446 4.2.1, D.1) – žiadny nový pokus so slabšou ponukou; ochrana
//!   proti zníženiu verzie (RFC 8446 4.1.3) sa kontroluje **ako prvá**,
//! - len **ECDHE** (dopredná bezpečnosť, RFC 8422) a **AEAD**: ChaCha20-Poly1305 (RFC 7905 – rýchla na RPi bez
//!   inštrukcií AES), AES-GCM (RFC 5288, RFC 5289); žiadne statické RSA, DHE, CBC ani kompresia; poradie podľa
//!   hardvéru ako v TLS 1.3 (H123, [`ponuka`]),
//! - úplná výmena (RFC 5246 7.3): Certificate → ServerKeyExchange (podpis nad oboma náhodnými hodnotami
//!   a parametrami, RFC 8422 5.4) → [CertificateRequest] → ServerHelloDone; klient pošle [prázdny Certificate]
//!   ClientKeyExchange, ChangeCipherSpec, Finished a čaká na ChangeCipherSpec a Finished servera,
//! - hlavné tajomstvo cez **extended master secret** (RFC 7627 4), keď ho server potvrdí; inak klasicky
//!   (RFC 5246 8.1) – klient reláciu nikdy neobnovuje ani znovu nevyjednáva, útok tromi výmenami (RFC 7627 1)
//!   preto nehrozí,
//! - **renegotiation_info** (RFC 5746) je povinné: server bez neho sa odmietne (je zraniteľný vložením
//!   predpony do spojenia, RFC 5746 1); HelloRequest po výmene klient odmietne upozornením no_renegotiation,
//! - záznamy (RFC 5246 6.2.3.3): doplnkové údaje AEAD = poradie ‖ typ ‖ verzia ‖ dĺžka otvoreného textu; nonce
//!   GCM = soľ 4 B ‖ explicitná časť 8 B (klient posiela poradové číslo, RFC 5288 3), nonce ChaCha20 = IV ⊕
//!   poradie (RFC 7905 2).
//!
//! Dohoda o kľúči (RFC 8422 5.10, 5.11): X25519 (RFC 7748) tým istým dočasným kľúčom ako key_share TLS 1.3 –
//! spojenie použije len jednu verziu, kľúč sa teda použije raz – alebo secp256r1 (P-256), secp384r1 (P-384): nový
//! tajný kľúč zo 40 B, resp. 56 B náhody (FIPS 186-5 A.2.1) až vtedy, keď krivku server zvolí v ServerKeyExchange
//! (chladný systém). Ponuka skupín v supported_groups obmedzuje aj krivku certifikátu ECDSA servera (RFC 8422 5.1).

use std::io::{self, Read, Write};

use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::rovnake;

use super::{
    CERTIFICATE, CERTIFICATE_REQUEST, Chyba, Citac, FINISHED, Hash, NAJVIAC_OBSAH, NAJVIAC_SPRAVA,
    NEW_SESSION_TICKET, Overovac, PODPISY, Prepis, ROZ_ALPN, ROZ_SERVER_NAME, ROZ_SUPPORTED_VERSIONS,
    SKUPINA_SECP256R1, SKUPINA_SECP384R1, SKUPINA_X25519, Sada, Sifra, Smer, TajnyNist, Tls, VerejnyKluc,
    ZAZNAM_CCS, ZAZNAM_DATA, ZAZNAM_UPOZORNENIE, ZAZNAM_VYMENA, citaj_zaznam, rozsirenie, s_dlzkou2,
    sprava_vymeny, unreachable_aes, upozornenie,
};
use crate::x509::{OID_EC, OID_RSA};

const TLS12: u16 = 0x0303;

const HELLO_REQUEST: u8 = 0;
const SERVER_KEY_EXCHANGE: u8 = 12;
const SERVER_HELLO_DONE: u8 = 14;
const CLIENT_KEY_EXCHANGE: u8 = 16;

const ROZ_EC_POINT_FORMATS: u16 = 11;
const ROZ_EXTENDED_MASTER_SECRET: u16 = 23;
const ROZ_RENEGOTIATION_INFO: u16 = 0xff01;

/// ECParameters.curve_type = named_curve (RFC 8422 5.4) – iné typy sú zastarané.
const NAMED_CURVE: u8 = 3;

/// Upozornenia (RFC 5246 7.2).
const BAD_RECORD_MAC: u8 = 20;
const HANDSHAKE_FAILURE: u8 = 40;
const BAD_CERTIFICATE: u8 = 42;
const ILLEGAL_PARAMETER: u8 = 47;
const DECRYPT_ERROR: u8 = 51;
const NO_RENEGOTIATION: u8 = 100;

/// Začiatok posledných 8 B ServerHello.random, keď server TLS 1.3 vyjednal nižšiu verziu (RFC 8446 4.1.3):
/// „DOWNGRD“ ‖ 01 (TLS 1.2) alebo ‖ 00 (TLS 1.1 a staršie).
const ZOSTUP: [u8; 7] = *b"DOWNGRD";

/// Začiatok textu chyby zlého podpisu ServerKeyExchange (upozornenie decrypt_error, RFC 5246 7.2.2).
const PODPIS_SKE: &str = "podpis ServerKeyExchange";

/// Sady TLS 1.2 v poradí ponuky (za sadami TLS 1.3) **bez** inštrukcií AES: ChaCha20-Poly1305 prvá (rýchla aj
/// v softvéri – RPi 3, RPi 4/400), potom AES-128-GCM a AES-256-GCM. Pri každej najprv ECDSA, potom RSA.
const PONUKA_SOFT: [Sada; 6] = [
    Sada::EcdsaChacha20Poly1305,
    Sada::RsaChacha20Poly1305,
    Sada::EcdsaAes128Gcm,
    Sada::RsaAes128Gcm,
    Sada::EcdsaAes256Gcm,
    Sada::RsaAes256Gcm,
];

/// H123: sady TLS 1.2 v poradí ponuky **s** inštrukciami AES a polynomického násobenia (X96, Odroid C4, RPi 5,
/// PC): AES-128-GCM, AES-256-GCM, až potom ChaCha20-Poly1305. Pri každej najprv ECDSA, potom RSA.
const PONUKA_HW: [Sada; 6] = [
    Sada::EcdsaAes128Gcm,
    Sada::RsaAes128Gcm,
    Sada::EcdsaAes256Gcm,
    Sada::RsaAes256Gcm,
    Sada::EcdsaChacha20Poly1305,
    Sada::RsaChacha20Poly1305,
];

/// H123: sady TLS 1.2 v poradí ponuky podľa hardvéru (`aes_hw` – [`super::aes_v_hardveri`]); množina je rovnaká.
pub(super) fn ponuka(aes_hw: bool) -> [Sada; 6] {
    if aes_hw { PONUKA_HW } else { PONUKA_SOFT }
}

impl Sada {
    /// Sada TLS 1.2 z ponuky klienta (iná – aj sada TLS 1.3 – je porušenie protokolu).
    fn z12(kod: u16) -> Option<Sada> {
        PONUKA_SOFT.into_iter().find(|s| *s as u16 == kod)
    }
    /// ECDHE_ECDSA (kľúč EC v certifikáte), inak ECDHE_RSA (RFC 8422 5.3).
    fn ecdsa(self) -> bool {
        matches!(self, Sada::EcdsaChacha20Poly1305 | Sada::EcdsaAes128Gcm | Sada::EcdsaAes256Gcm)
    }
    fn chacha(self) -> bool {
        matches!(self, Sada::EcdsaChacha20Poly1305 | Sada::RsaChacha20Poly1305)
    }
}

/// Rozšírenia ClientHello pre TLS 1.2: ec_point_formats = [uncompressed] (RFC 8422 5.1.2), extended_master_secret
/// (RFC 7627 5.1) a prázdne renegotiation_info (RFC 5746 3.4).
pub(super) fn rozsirenia(r: &mut Vec<u8>) {
    rozsirenie(r, ROZ_EC_POINT_FORMATS, &[1, 0]);
    rozsirenie(r, ROZ_EXTENDED_MASTER_SECRET, &[]);
    rozsirenie(r, ROZ_RENEGOTIATION_INFO, &[0]);
}

/// Zvolil server TLS 1.2? Áno, keď ServerHello nemá rozšírenie supported_versions – vtedy platí legacy_version
/// (RFC 8446 4.1.3, 4.2.1). HelloRetryRequest ho má vždy (RFC 8446 4.1.4). Verziu a ostatné overí až
/// `nadviaz` (alebo rozbor TLS 1.3).
pub(super) fn zvolil_tls12(telo: &[u8]) -> Result<bool, Chyba> {
    let mut c = Citac::novy(telo);
    c.bajty(2 + 32)?;
    c.vektor1()?;
    c.bajty(3)?;
    if c.koniec() {
        return Ok(true);
    }
    let mut r = Citac::novy(c.vektor2()?);
    while !r.koniec() {
        if r.u16()? == ROZ_SUPPORTED_VERSIONS {
            return Ok(false);
        }
        r.vektor2()?;
    }
    Ok(true)
}

/// Čo klient poslal v ClientHello – vstup pre dokončenie výmeny TLS 1.2.
pub(super) struct Klient<'a> {
    /// celá správa ClientHello (prepis výmeny)
    pub ch: &'a [u8],
    /// ClientHello.random
    pub nahodne: &'a [u8; 32],
    /// legacy_session_id – v TLS 1.2 session_id; klient reláciu nikdy neobnovuje
    pub relacia: &'a [u8; 32],
    /// tajný kľúč X25519 z key_share
    pub x25519: [u8; 32],
    /// náhoda z jadra – 40 B na tajný kľúč secp256r1 alebo 56 B na secp384r1, ak krivku server zvolí (prvý
    /// ClientHello nesie podiel len X25519)
    pub nahoda: &'a mut dyn FnMut(&mut [u8]),
}

/// Skupina dohody o kľúči ECDHE v TLS 1.2 (RFC 8422 5.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skupina {
    /// RFC 7748; verejný kľúč 32 B (RFC 8422 5.4.1)
    X25519,
    /// P-256; verejný kľúč 65 B 04 ‖ X ‖ Y – len nekomprimovaný tvar (RFC 8422 5.4.1, 5.1.2)
    Secp256r1,
    /// P-384; verejný kľúč 97 B 04 ‖ X ‖ Y – len nekomprimovaný tvar (RFC 8422 5.4.1, 5.1.2)
    Secp384r1,
}

impl Skupina {
    fn z(kod: u16) -> Option<Skupina> {
        match kod {
            SKUPINA_X25519 => Some(Skupina::X25519),
            SKUPINA_SECP256R1 => Some(Skupina::Secp256r1),
            SKUPINA_SECP384R1 => Some(Skupina::Secp384r1),
            _ => None,
        }
    }
}

/// ECDHE (RFC 8422 5.10, 5.11): verejný kľúč klienta pre ClientKeyExchange a spoločné tajomstvo (premaster
/// secret = súradnica x pri P-256 a P-384). Nulový výsledok X25519 (bod malého rádu) aj neplatný bod P-256 alebo
/// P-384 (SEC 1 v2 3.2.2.1) sa odmietne.
fn dohoda(skupina: Skupina, k: &mut Klient<'_>, verejny_servera: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Chyba> {
    match skupina {
        Skupina::X25519 => {
            let v: [u8; 32] =
                verejny_servera.try_into().map_err(|_| Chyba::Protokol("dĺžka kľúča X25519 servera"))?;
            let spolocne = sklenik_korene::spolocne_tajomstvo(&k.x25519, &v);
            let verejny = sklenik_korene::verejny_kluc(&k.x25519);
            k.x25519.fill(0);
            let s = spolocne.ok_or(Chyba::Protokol("kľúč X25519 servera je nulový"))?;
            Ok((verejny.to_vec(), s.to_vec()))
        }
        Skupina::Secp256r1 | Skupina::Secp384r1 => {
            k.x25519.fill(0);
            let kod = if skupina == Skupina::Secp256r1 { SKUPINA_SECP256R1 } else { SKUPINA_SECP384R1 };
            let (d, verejny) = TajnyNist::novy(kod, k.nahoda)?;
            let s = d.spolocne(verejny_servera).map_err(Chyba::Protokol)?;
            Ok((verejny, s))
        }
    }
}

/// PRF TLS 1.2 (RFC 5246 5): P_hash(tajomstvo, menovka ‖ semeno) s HMAC odtlačkom sady, skrátené na `dlzka` B.
fn prf(h: Hash, tajomstvo: &[u8], menovka: &[u8], semeno: &[u8], dlzka: usize) -> Vec<u8> {
    let mut s = menovka.to_vec();
    s.extend_from_slice(semeno);
    // A(1) = HMAC(tajomstvo, A(0)), A(0) = menovka ‖ semeno
    let mut a = h.hmac(tajomstvo, &s);
    let mut von = Vec::with_capacity(dlzka + h.dlzka());
    while von.len() < dlzka {
        let mut x = a.clone();
        x.extend_from_slice(&s);
        von.extend(h.hmac(tajomstvo, &x));
        a = h.hmac(tajomstvo, &a);
    }
    von.truncate(dlzka);
    von
}

/// Kľúče prenosu z key_block (RFC 5246 6.3): (zápis klienta, zápis servera). AEAD nemá kľúč MAC; IV je soľ 4 B
/// pri GCM (RFC 5288 3) a 12 B pri ChaCha20-Poly1305 (RFC 7905 2).
fn kluce_prenosu(sada: Sada, hlavne: &[u8], klient: &[u8; 32], server: &[u8; 32]) -> (Smer, Smer) {
    let k = sada.dlzka_kluca();
    let iv = if sada.chacha() { 12 } else { 4 };
    let semeno = [&server[..], &klient[..]].concat();
    let blok = prf(sada.hash(), hlavne, b"key expansion", &semeno, 2 * k + 2 * iv);
    let (kluc_k, zvysok) = blok.split_at(k);
    let (kluc_s, zvysok) = zvysok.split_at(k);
    let (iv_k, iv_s) = zvysok.split_at(iv);
    (smer(sada, kluc_k, iv_k), smer(sada, kluc_s, iv_s))
}

fn smer(sada: Sada, kluc: &[u8], iv: &[u8]) -> Smer {
    // pri GCM ostanú bajty 4 … 11 nulové – Smer::nonce() potom dá soľ ‖ poradie (explicitná časť = poradie)
    let mut v = [0u8; 12];
    v[..iv.len()].copy_from_slice(iv);
    let sifra = if sada.chacha() {
        Sifra::Chacha(kluc.try_into().unwrap_or([0; 32]))
    } else {
        Sifra::Aes(AesGcm::novy(kluc).unwrap_or_else(unreachable_aes))
    };
    Smer { sada, tajomstvo: Vec::new(), sifra, iv: v, poradie: 0 }
}

/// Doplnkové údaje AEAD (RFC 5246 6.2.3.3): seq_num ‖ typ ‖ verzia ‖ dĺžka otvoreného textu.
fn doplnok(poradie: u64, typ: u8, dlzka: usize) -> [u8; 13] {
    let mut a = [0u8; 13];
    a[..8].copy_from_slice(&poradie.to_be_bytes());
    a[8] = typ;
    a[9..11].copy_from_slice(&TLS12.to_be_bytes());
    a[11..].copy_from_slice(&(dlzka as u16).to_be_bytes());
    a
}

/// Zašifruje záznam TLS 1.2 typu `typ` (RFC 5246 6.2.3.3) – volá ho `Smer::zasifruj` pre sady TLS 1.2.
pub(super) fn zasifruj(s: &mut Smer, typ: u8, obsah: &[u8]) -> Vec<u8> {
    let aad = doplnok(s.poradie, typ, obsah.len());
    // GCM: explicitná časť nonce = poradové číslo (RFC 5288 3 – každé použité raz); ChaCha20 ju nemá
    let explicitny = s.poradie.to_be_bytes();
    let explicitny: &[u8] = if s.sada.chacha() { &[] } else { &explicitny };
    let nonce = s.nonce();
    let mut d = obsah.to_vec();
    let znacka = match &s.sifra {
        Sifra::Aes(g) => g.zasifruj(&nonce, &aad, &mut d),
        Sifra::Chacha(k) => sklenik_korene::zasifruj(k, &nonce, &aad, &mut d),
    };
    s.poradie += 1;
    let dlzka = explicitny.len() + d.len() + 16;
    let mut z = Vec::with_capacity(5 + dlzka);
    z.push(typ);
    z.extend_from_slice(&TLS12.to_be_bytes());
    z.extend_from_slice(&(dlzka as u16).to_be_bytes());
    z.extend_from_slice(explicitny);
    z.extend_from_slice(&d);
    z.extend_from_slice(&znacka);
    z
}

/// Dešifruje telo záznamu TLS 1.2; vráti (typ, obsah). Otvorený text nad 2¹⁴ B je chyba (record_overflow,
/// RFC 5246 6.2.3).
pub(super) fn desifruj(s: &mut Smer, hlavicka: &[u8; 5], telo: &[u8]) -> Result<(u8, Vec<u8>), Chyba> {
    let typ = hlavicka[0];
    let (nonce, sifrovane) = if s.sada.chacha() {
        (s.nonce(), telo)
    } else {
        let (explicitny, zvysok) = telo.split_at_checked(8).ok_or(Chyba::Protokol("príliš krátky záznam"))?;
        let mut n = s.iv;
        n[4..].copy_from_slice(explicitny);
        (n, zvysok)
    };
    if sifrovane.len() < 16 {
        return Err(Chyba::Protokol("príliš krátky záznam"));
    }
    let (data, znacka) = sifrovane.split_at(sifrovane.len() - 16);
    if data.len() > NAJVIAC_OBSAH {
        return Err(Chyba::Protokol("záznam dlhší ako 2^14 (record_overflow)"));
    }
    let aad = doplnok(s.poradie, typ, data.len());
    let mut d = data.to_vec();
    let ok = match &s.sifra {
        Sifra::Aes(g) => g.desifruj(&nonce, &aad, &mut d, znacka).is_ok(),
        Sifra::Chacha(k) => {
            let z: [u8; 16] = znacka.try_into().map_err(|_| Chyba::ZlyZaznam)?;
            sklenik_korene::desifruj(k, &nonce, &aad, &mut d, &z).is_ok()
        }
    };
    if !ok {
        return Err(Chyba::ZlyZaznam);
    }
    s.poradie += 1;
    Ok((typ, d))
}

/// Čo klient potrebuje zo ServerHello TLS 1.2.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ServerHello12 {
    nahodne: [u8; 32],
    sada: Sada,
    /// server potvrdil extended_master_secret (RFC 7627 5.2)
    ems: bool,
    alpn: Option<String>,
}

/// Rozbor ServerHello TLS 1.2 (RFC 5246 7.4.1.3) – telo bez hlavičky správy. Ako prvé ochrana proti zníženiu
/// verzie (RFC 8446 4.1.3).
fn precitaj_server_hello(telo: &[u8], relacia: &[u8; 32]) -> Result<ServerHello12, Chyba> {
    let mut c = Citac::novy(telo);
    let verzia = c.u16()?;
    let mut nahodne = [0u8; 32];
    nahodne.copy_from_slice(c.bajty(32)?);
    if nahodne[24..31] == ZOSTUP && nahodne[31] <= 1 {
        return Err(Chyba::Protokol(
            "ochrana proti zníženiu verzie – niekto vnútil starší protokol (RFC 8446 4.1.3)",
        ));
    }
    if verzia != TLS12 {
        return Err(Chyba::Nezhoda("TLS 1.3 ani TLS 1.2 (server zvolil inú verziu)"));
    }
    let relacia_servera = c.vektor1()?;
    if relacia_servera.len() > 32 {
        return Err(Chyba::Protokol("session_id dlhšie ako 32 B"));
    }
    if relacia_servera == relacia {
        return Err(Chyba::Protokol("server obnovuje reláciu – klient relácie neobnovuje"));
    }
    let sada = Sada::z12(c.u16()?).ok_or(Chyba::Protokol("sada mimo ponuky (TLS 1.2)"))?;
    if c.u8()? != 0 {
        return Err(Chyba::Protokol("kompresia"));
    }
    let (mut ems, mut ri, mut alpn) = (false, false, None);
    if !c.koniec() {
        let mut r = Citac::novy(c.vektor2()?);
        if !c.koniec() {
            return Err(Chyba::Protokol("údaje za rozšíreniami ServerHello"));
        }
        let mut videne = Vec::new();
        while !r.koniec() {
            let typ = r.u16()?;
            let d = r.vektor2()?;
            if videne.contains(&typ) {
                return Err(Chyba::Protokol("rozšírenie v ServerHello dvakrát (RFC 5246 7.4.1.4)"));
            }
            videne.push(typ);
            match typ {
                // potvrdenie SNI je prázdne (RFC 6066 3)
                ROZ_SERVER_NAME if d.is_empty() => {}
                ROZ_EC_POINT_FORMATS => {
                    let mut f = Citac::novy(d);
                    if !f.vektor1()?.contains(&0) || !f.koniec() {
                        return Err(Chyba::Protokol("ec_point_formats bez uncompressed (RFC 8422 5.2)"));
                    }
                }
                ROZ_ALPN => {
                    let mut a = Citac::novy(d);
                    let mut zoznam = Citac::novy(a.vektor2()?);
                    if zoznam.vektor1()? != b"http/1.1" || !zoznam.koniec() || !a.koniec() {
                        return Err(Chyba::Protokol("ALPN mimo ponuky (RFC 7301 3.1)"));
                    }
                    alpn = Some("http/1.1".to_string());
                }
                ROZ_EXTENDED_MASTER_SECRET if d.is_empty() => ems = true,
                // prázdne renegotiated_connection pri prvej výmene (RFC 5746 3.4)
                ROZ_RENEGOTIATION_INFO if d == [0] => ri = true,
                ROZ_SERVER_NAME | ROZ_EXTENDED_MASTER_SECRET | ROZ_RENEGOTIATION_INFO => {
                    return Err(Chyba::Protokol("neplatný obsah rozšírenia ServerHello"));
                }
                _ => return Err(Chyba::Protokol("rozšírenie, ktoré klient neponúkol (RFC 5246 7.4.1.4)")),
            }
        }
    }
    if !ri {
        return Err(Chyba::Nezhoda("bezpečné opätovné vyjednávanie (renegotiation_info, RFC 5746)"));
    }
    Ok(ServerHello12 { nahodne, sada, ems, alpn })
}

/// Certificate TLS 1.2 (RFC 5246 7.4.2): reťaz certifikátov v DER, server prvý.
fn precitaj_certifikaty(telo: &[u8]) -> Result<Vec<Vec<u8>>, Chyba> {
    let mut c = Citac::novy(telo);
    let mut zoznam = Citac::novy(c.vektor3()?);
    if !c.koniec() {
        return Err(Chyba::Protokol("údaje za zoznamom certifikátov"));
    }
    let mut retaz = Vec::new();
    while !zoznam.koniec() {
        retaz.push(zoznam.vektor3()?.to_vec());
    }
    if retaz.is_empty() {
        return Err(Chyba::Overenie("server neposlal certifikát".into()));
    }
    Ok(retaz)
}

/// ServerKeyExchange pre ECDHE (RFC 8422 5.4): skupina, kľúč servera a podpis nad
/// client_random ‖ server_random ‖ ServerECDHParams kľúčom z certifikátu. Schéma musí byť z ponuky klienta
/// (RFC 5246 7.4.1.4.1) a sedieť so sadou – ECDSA pri ECDHE_ECDSA, RSA pri ECDHE_RSA.
fn over_ske(
    telo: &[u8],
    sada: Sada,
    kluc: &VerejnyKluc,
    overovac: &dyn Overovac,
    klient: &[u8; 32],
    server: &[u8; 32],
) -> Result<(Skupina, Vec<u8>), Chyba> {
    let mut c = Citac::novy(telo);
    if c.u8()? != NAMED_CURVE {
        return Err(Chyba::Protokol("ECDHE bez pomenovanej skupiny (RFC 8422 5.4)"));
    }
    let kod = c.u16()?;
    let verejny = c.vektor1()?;
    let parametre = &telo[..c.i];
    let schema = c.u16()?;
    let podpis = c.vektor2()?;
    if !c.koniec() {
        return Err(Chyba::Protokol("údaje za podpisom ServerKeyExchange"));
    }
    // klient ponúka v supported_groups len skupiny, ktoré vie aj v TLS 1.2 – iná je porušenie (RFC 8422 5.4)
    let skupina = Skupina::z(kod).ok_or(Chyba::Protokol("skupina ECDHE mimo ponuky (RFC 8422 5.4)"))?;
    let ecdsa = matches!(schema, 0x0403 | 0x0503);
    if !PODPISY.contains(&schema) || ecdsa != sada.ecdsa() {
        return Err(Chyba::Overenie(format!(
            "{PODPIS_SKE}: schéma 0x{schema:04x} mimo ponuky alebo nesedí so sadou {}",
            sada.meno()
        )));
    }
    let mut sprava = Vec::with_capacity(64 + parametre.len());
    sprava.extend_from_slice(klient);
    sprava.extend_from_slice(server);
    sprava.extend_from_slice(parametre);
    overovac
        .over_podpis_tls12(kluc, schema, &sprava, podpis)
        .map_err(|e| Chyba::Overenie(format!("{PODPIS_SKE}: {e}")))?;
    Ok((skupina, verejny.to_vec()))
}

/// CertificateRequest (RFC 5246 7.4.4) – len kontrola tvaru; klient certifikát nemá.
fn precitaj_ziadost(telo: &[u8]) -> Result<(), Chyba> {
    let mut c = Citac::novy(telo);
    if c.vektor1()?.is_empty() {
        return Err(Chyba::Protokol("CertificateRequest bez typov"));
    }
    c.vektor2()?;
    c.vektor2()?;
    if !c.koniec() {
        return Err(Chyba::Protokol("údaje za CertificateRequest"));
    }
    Ok(())
}

/// Upozornenie servera v TLS 1.2: varovanie (úroveň 1, nie close_notify) sa preskočí (RFC 5246 7.2.2 – napr.
/// unrecognized_name alebo no_renegotiation); iné ukončí výmenu aj spojenie.
fn varovanie(obsah: &[u8]) -> Result<(), Chyba> {
    match obsah {
        [1, kod] if *kod != 0 => Ok(()),
        _ => Err(upozornenie(obsah)),
    }
}

/// Dĺžka správy výmeny z hlavičky (3 B za typom).
fn dlzka_spravy(z: &[u8]) -> usize {
    ((z[1] as usize) << 16) | ((z[2] as usize) << 8) | z[3] as usize
}

/// Udalosť pri čítaní výmeny: celá správa (s hlavičkou) alebo ChangeCipherSpec.
enum Udalost {
    Sprava(Vec<u8>),
    Ccs,
}

/// Rozpracovaná výmena TLS 1.2 (úplná – klient reláciu neobnovuje ani znovu nevyjednáva).
struct Vymena<S> {
    prud: S,
    /// nespracované bajty správ výmeny (správa môže byť rozdelená do záznamov, záznam môže niesť viac správ)
    zasoba: Vec<u8>,
    /// kľúče servera po jeho ChangeCipherSpec
    citanie: Option<Smer>,
    /// kľúče klienta po vlastnom ChangeCipherSpec (aj pre zašifrované upozornenie pri chybe)
    zapis: Option<Smer>,
}

impl<S: Read + Write> Vymena<S> {
    /// Ďalšia celá správa alebo ChangeCipherSpec. HelloRequest počas výmeny sa ignoruje a nepatrí do prepisu
    /// (RFC 5246 7.4.1.1).
    fn dalsia(&mut self) -> Result<Udalost, Chyba> {
        loop {
            if self.zasoba.len() >= 4 {
                let n = dlzka_spravy(&self.zasoba);
                if n > NAJVIAC_SPRAVA {
                    return Err(Chyba::Protokol("správa výmeny je príliš dlhá"));
                }
                if self.zasoba.len() >= 4 + n {
                    let s: Vec<u8> = self.zasoba.drain(..4 + n).collect();
                    if s[0] == HELLO_REQUEST && n == 0 {
                        continue;
                    }
                    return Ok(Udalost::Sprava(s));
                }
            }
            let (typ, h, telo) = citaj_zaznam(&mut self.prud)?;
            if h[1..3] != TLS12.to_be_bytes() {
                return Err(Chyba::Protokol("verzia záznamu nie je TLS 1.2"));
            }
            let (typ, obsah) = match self.citanie.as_mut() {
                Some(k) if typ != ZAZNAM_CCS => k.desifruj(&h, &telo)?,
                _ if telo.len() > NAJVIAC_OBSAH => return Err(Chyba::Protokol("záznam dlhší ako 2^14")),
                _ => (typ, telo),
            };
            match typ {
                ZAZNAM_VYMENA if !obsah.is_empty() => self.zasoba.extend_from_slice(&obsah),
                // ChangeCipherSpec len raz a len na hranici správ (RFC 5246 7.1)
                ZAZNAM_CCS if obsah == [1] && self.zasoba.is_empty() && self.citanie.is_none() => {
                    return Ok(Udalost::Ccs);
                }
                ZAZNAM_UPOZORNENIE => varovanie(&obsah)?,
                _ => return Err(Chyba::Protokol("neočakávaný záznam počas výmeny (TLS 1.2)")),
            }
        }
    }

    /// Ďalšia správa výmeny – ChangeCipherSpec tu prísť nesmie.
    fn sprava(&mut self) -> Result<Vec<u8>, Chyba> {
        match self.dalsia()? {
            Udalost::Sprava(s) => Ok(s),
            Udalost::Ccs => Err(Chyba::Protokol("ChangeCipherSpec mimo poradia")),
        }
    }

    /// Správa daného typu (pridá ju do prepisu).
    fn ocakavaj(&mut self, druh: u8, prepis: &mut Prepis) -> Result<Vec<u8>, Chyba> {
        let s = self.sprava()?;
        if s[0] != druh {
            return Err(Chyba::Protokol("neočakávaná správa výmeny (TLS 1.2)"));
        }
        prepis.pridaj(&s);
        Ok(s)
    }

    /// Celá výmena po ServerHello; vráti dohodnutú sadu a ALPN, kľúče ostanú v `citanie` a `zapis`.
    fn prebehni(
        &mut self,
        meno: &str,
        overovac: &dyn Overovac,
        mut k: Klient<'_>,
        sh_sprava: &[u8],
    ) -> Result<(Sada, Option<String>), Chyba> {
        let sh = precitaj_server_hello(&sh_sprava[4..], k.relacia)?;
        let hash = sh.sada.hash();
        let mut prepis = Prepis::novy(hash);
        prepis.pridaj(k.ch);
        prepis.pridaj(sh_sprava);

        // Certificate – reťaz a meno overí ten istý overovač ako v TLS 1.3; typ kľúča podľa sady (RFC 8422 5.3)
        let s = self.ocakavaj(CERTIFICATE, &mut prepis)?;
        let kluc = overovac.over_retaz(&precitaj_certifikaty(&s[4..])?, meno).map_err(Chyba::Overenie)?;
        if kluc.algoritmus != if sh.sada.ecdsa() { OID_EC } else { OID_RSA } {
            return Err(Chyba::Overenie(format!("typ kľúča certifikátu nesedí so sadou {}", sh.sada.meno())));
        }
        let s = self.ocakavaj(SERVER_KEY_EXCHANGE, &mut prepis)?;
        let (skupina, verejny) = over_ske(&s[4..], sh.sada, &kluc, overovac, k.nahodne, &sh.nahodne)?;
        let mut s = self.sprava()?;
        let ziada = s[0] == CERTIFICATE_REQUEST;
        if ziada {
            precitaj_ziadost(&s[4..])?;
            prepis.pridaj(&s);
            s = self.sprava()?;
        }
        if s != [SERVER_HELLO_DONE, 0, 0, 0] {
            return Err(Chyba::Protokol("očakávaný prázdny ServerHelloDone"));
        }
        prepis.pridaj(&s);
        if !self.zasoba.is_empty() {
            return Err(Chyba::Protokol("údaje za ServerHelloDone"));
        }

        // druhý let klienta: [prázdny Certificate] ClientKeyExchange, ChangeCipherSpec, Finished
        let (verejny_klienta, mut premaster) = dohoda(skupina, &mut k, &verejny)?;
        let mut spravy = Vec::new();
        if ziada {
            // klient certifikát nemá – prázdny zoznam (RFC 5246 7.4.6)
            spravy.extend(sprava_vymeny(CERTIFICATE, &[0, 0, 0]));
        }
        let mut cke = vec![verejny_klienta.len() as u8];
        cke.extend_from_slice(&verejny_klienta);
        spravy.extend(sprava_vymeny(CLIENT_KEY_EXCHANGE, &cke));
        prepis.pridaj(&spravy);
        let mut hlavne = if sh.ems {
            // session_hash = odtlačok prepisu po ClientKeyExchange (RFC 7627 3, 4)
            prf(hash, &premaster, b"extended master secret", &prepis.odtlacok(), 48)
        } else {
            prf(hash, &premaster, b"master secret", &[&k.nahodne[..], &sh.nahodne].concat(), 48)
        };
        premaster.fill(0);
        let (mut zapis, citanie) = kluce_prenosu(sh.sada, &hlavne, k.nahodne, &sh.nahodne);
        let fin = sprava_vymeny(FINISHED, &prf(hash, &hlavne, b"client finished", &prepis.odtlacok(), 12));
        prepis.pridaj(&fin);
        let mut z = vec![ZAZNAM_VYMENA, 3, 3];
        s_dlzkou2(&mut z, &spravy);
        z.extend_from_slice(&[ZAZNAM_CCS, 3, 3, 0, 1, 1]);
        z.extend(zapis.zasifruj(ZAZNAM_VYMENA, &fin));
        self.zapis = Some(zapis);
        self.prud.write_all(&z)?;
        self.prud.flush()?;

        // server: [NewSessionTicket] ChangeCipherSpec Finished (RFC 5246 7.3, RFC 5077 3.3)
        loop {
            match self.dalsia()? {
                Udalost::Ccs => break,
                // lístok klient nežiadal – do prepisu patrí, obsah sa zahodí
                Udalost::Sprava(s) if s[0] == NEW_SESSION_TICKET => prepis.pridaj(&s),
                Udalost::Sprava(_) => return Err(Chyba::Protokol("očakávaný ChangeCipherSpec servera")),
            }
        }
        self.citanie = Some(citanie);
        let s = self.sprava()?;
        let ocakavane = prf(hash, &hlavne, b"server finished", &prepis.odtlacok(), 12);
        hlavne.fill(0);
        if s[0] != FINISHED {
            return Err(Chyba::Protokol("očakávaný Finished servera"));
        }
        if !rovnake(&ocakavane, &s[4..]) {
            return Err(Chyba::ZlaVymena);
        }
        if !self.zasoba.is_empty() {
            return Err(Chyba::Protokol("údaje za Finished servera v tom istom zázname"));
        }
        Ok((sh.sada, sh.alpn))
    }

    /// Fatálne upozornenie serveru pri chybe výmeny (RFC 5246 7.2) – po vlastnom ChangeCipherSpec zašifrované.
    /// Chyba zápisu sa ignoruje (spojenie aj tak končí).
    fn upozorni(&mut self, e: &Chyba) {
        let kod = match e {
            Chyba::Spojenie(_) | Chyba::Upozornenie(_) => return,
            Chyba::Protokol(_) => ILLEGAL_PARAMETER,
            Chyba::Nezhoda(_) => HANDSHAKE_FAILURE,
            Chyba::Overenie(t) if t.starts_with(PODPIS_SKE) => DECRYPT_ERROR,
            Chyba::Overenie(_) => BAD_CERTIFICATE,
            Chyba::ZlaVymena => DECRYPT_ERROR,
            Chyba::ZlyZaznam => BAD_RECORD_MAC,
        };
        let z = match self.zapis.as_mut() {
            Some(k) => k.zasifruj(ZAZNAM_UPOZORNENIE, &[2, kod]),
            None => vec![ZAZNAM_UPOZORNENIE, 3, 3, 0, 2, 2, kod],
        };
        let _ = self.prud.write_all(&z).and_then(|_| self.prud.flush());
    }
}

/// Dokončí výmenu TLS 1.2 po ServerHello (`sh` = celá správa, `zvysok` = ďalšie bajty výmeny z toho istého
/// záznamu). Pri chybe pošle serveru upozornenie.
pub(super) fn nadviaz<S: Read + Write>(
    prud: S,
    meno: &str,
    overovac: &dyn Overovac,
    klient: Klient<'_>,
    sh: &[u8],
    zvysok: Vec<u8>,
) -> Result<Tls<S>, Chyba> {
    let mut v = Vymena { prud, zasoba: zvysok, citanie: None, zapis: None };
    match v.prebehni(meno, overovac, klient, sh) {
        Ok((sada, alpn)) => match (v.citanie, v.zapis) {
            (Some(citanie), Some(zapis)) => Ok(Tls {
                prud: v.prud,
                citanie,
                zapis,
                prijate: Vec::new(),
                precitane: 0,
                vymena: Vec::new(),
                koniec: false,
                skratene: false,
                sada,
                alpn,
            }),
            // nenastane – oba kľúče sa nastavia pred Finished servera
            _ => Err(Chyba::Protokol("kľúče prenosu")),
        },
        Err(e) => {
            v.upozorni(&e);
            Err(e)
        }
    }
}

/// Správy výmeny po nadviazaní TLS 1.2: HelloRequest (opätovné vyjednávanie) klient odmietne varovaním
/// no_renegotiation (RFC 5246 7.4.1.1, 7.2.2), NewSessionTicket ignoruje, iné sú porušenie.
fn po_vymene<S: Read + Write>(t: &mut Tls<S>, obsah: &[u8]) -> Result<(), Chyba> {
    if obsah.is_empty() {
        return Err(Chyba::Protokol("prázdny záznam výmeny"));
    }
    t.vymena.extend_from_slice(obsah);
    while t.vymena.len() >= 4 {
        let n = dlzka_spravy(&t.vymena);
        if n > NAJVIAC_SPRAVA {
            return Err(Chyba::Protokol("správa po výmene je príliš dlhá"));
        }
        if t.vymena.len() < 4 + n {
            break;
        }
        let s: Vec<u8> = t.vymena.drain(..4 + n).collect();
        match s[0] {
            HELLO_REQUEST if n == 0 => {
                let z = t.zapis.zasifruj(ZAZNAM_UPOZORNENIE, &[1, NO_RENEGOTIATION]);
                t.prud.write_all(&z)?;
                t.prud.flush()?;
            }
            NEW_SESSION_TICKET => {}
            _ => return Err(Chyba::Protokol("neočakávaná správa po výmene (TLS 1.2)")),
        }
    }
    Ok(())
}

/// Čítanie aplikačných dát spojenia TLS 1.2 ([`Read`] pre [`Tls`]).
pub(super) fn citaj<S: Read + Write>(t: &mut Tls<S>, buf: &mut [u8]) -> io::Result<usize> {
    while t.precitane >= t.prijate.len() {
        if t.koniec {
            return Ok(0);
        }
        let (typ, h, telo) = match citaj_zaznam(&mut t.prud) {
            Ok(z) => z,
            Err(Chyba::Spojenie(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                // spojenie skončilo bez close_notify – pri HTTP s dĺžkou tela to rozhodne vyššia vrstva
                // (H115: telo do konca spojenia je neúplné – [`Tls::bez_close_notify`])
                t.koniec = true;
                t.skratene = true;
                return Ok(0);
            }
            Err(e) => return Err(e.into()),
        };
        // ChangeCipherSpec po výmene by bol opätovné vyjednávanie – klient ho nerobí
        if h[1..3] != TLS12.to_be_bytes() || !matches!(typ, ZAZNAM_DATA | ZAZNAM_VYMENA | ZAZNAM_UPOZORNENIE)
        {
            return Err(Chyba::Protokol("neočakávaný záznam po výmene (TLS 1.2)").into());
        }
        let (typ, obsah) = t.citanie.desifruj(&h, &telo)?;
        match typ {
            ZAZNAM_DATA => {
                t.prijate = obsah;
                t.precitane = 0;
            }
            ZAZNAM_VYMENA => po_vymene(t, &obsah)?,
            _ => match varovanie(&obsah) {
                Ok(()) => {}
                Err(Chyba::Spojenie(_)) => {
                    t.koniec = true;
                    return Ok(0);
                }
                Err(e) => return Err(e.into()),
            },
        }
    }
    let n = buf.len().min(t.prijate.len() - t.precitane);
    buf[..n].copy_from_slice(&t.prijate[t.precitane..t.precitane + n]);
    t.precitane += n;
    Ok(n)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use crate::tls::{NAHODA_NAJVIAC, SERVER_HELLO};
    use orchidea_kryptografia::hmac::Hmac;
    use orchidea_kryptografia::sha2::{Sha256, z_hex};
    use orchidea_kryptografia::{p256, p384};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    /// PRF TLS 1.2 (RFC 5246 5). SHA-256: vektor zo zoznamu IETF TLS (tajomstvo 9bbe…, menovka „test label“);
    /// SHA-384 aj SHA-256 vypočítal nezávislý rozhodca `openssl kdf -kdfopt digest:… TLS1-PRF` (pri písaní skúšky).
    #[test]
    fn prf_vektory() {
        let o = prf(
            Hash::S256,
            &z_hex("9bbe436ba940f017b17652849a71db35"),
            b"test label",
            &z_hex("a0ba9f936cda311827a6f796ffd5198c"),
            100,
        );
        assert_eq!(
            o,
            z_hex(
                "e3f229ba727be17b8d122620557cd453c2aab21d07c3d495329b52d4e61edb5a6b301791e90d35c9c9a46b4e14baf9af\
                 0fa022f7077def17abfd3797c0564bab4fbc91666e9def9b97fce34f796789baa48082d122ee42c5a72e5a5110fff70187\
                 347b66"
            )
        );
        let o = prf(
            Hash::S384,
            &z_hex("b80b733d6ceefcdc71566ea48e5567df"),
            b"test label",
            &z_hex("cd665cf6a8447dd6ff8b27555edb7465"),
            148,
        );
        assert_eq!(
            o,
            z_hex(
                "7b0c18e9ced410ed1804f2cfa34a336a1c14dffb4900bb5fd7942107e81c83cde9ca0faa60be9fe34f82b1233c9146a0\
                 e534cb400fed2700884f9dc236f80edd8bfa961144c9e8d792eca722a7b32fc3d416d473ebc2c5fd4abfdad05d9184259b\
                 5bf8cd4d90fa0d31e2dec479e4f1a26066f2eea9a69236a3e52655c9e9aee691c8f3a26854308d5eaa3be85e0990703d73\
                 e56f"
            )
        );
    }

    #[test]
    fn zaznam_tls12_tam_a_spat_a_poskodenie() {
        for sada in PONUKA_SOFT {
            let (mut a, _) = kluce_prenosu(sada, &[5; 48], &[1; 32], &[2; 32]);
            let mut b = a.clone();
            let navyse = if sada.chacha() { 0 } else { 8 };
            for (i, sprava) in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"", &[0xab; 300]].into_iter().enumerate() {
                let z = a.zasifruj(ZAZNAM_DATA, sprava);
                let h: [u8; 5] = z[..5].try_into().unwrap();
                assert_eq!(&h[..3], &[ZAZNAM_DATA, 3, 3], "typ zostáva vonku (RFC 5246 6.2)");
                assert_eq!(z.len(), 5 + navyse + sprava.len() + 16);
                if !sada.chacha() {
                    assert_eq!(z[5..13], (i as u64).to_be_bytes(), "explicitná časť nonce GCM = poradie");
                }
                let (t, o) = b.desifruj(&h, &z[5..]).unwrap();
                assert_eq!((t, o.as_slice()), (ZAZNAM_DATA, sprava));
            }
            // poškodený obsah, iný typ v hlavičke (doplnkové údaje), ten istý záznam druhý raz
            let mut z = a.zasifruj(ZAZNAM_DATA, b"tajne");
            let mut h: [u8; 5] = z[..5].try_into().unwrap();
            z[5 + navyse] ^= 1;
            assert!(matches!(b.clone().desifruj(&h, &z[5..]), Err(Chyba::ZlyZaznam)));
            z[5 + navyse] ^= 1;
            h[0] = ZAZNAM_UPOZORNENIE;
            assert!(matches!(b.clone().desifruj(&h, &z[5..]), Err(Chyba::ZlyZaznam)), "typ je chránený");
            h[0] = ZAZNAM_DATA;
            let mut c = b.clone();
            c.desifruj(&h, &z[5..]).unwrap();
            assert!(c.desifruj(&h, &z[5..]).is_err(), "opakovaný záznam");
            assert!(b.desifruj(&h, &z[5..5 + navyse + 15]).is_err(), "kratší ako značka");
        }
    }

    /// Telo ServerHello TLS 1.2.
    fn server_hello(
        verzia: u16,
        nahodne: &[u8; 32],
        relacia: &[u8],
        sada: u16,
        roz: &[(u16, Vec<u8>)],
    ) -> Vec<u8> {
        let mut t = verzia.to_be_bytes().to_vec();
        t.extend_from_slice(nahodne);
        t.push(relacia.len() as u8);
        t.extend_from_slice(relacia);
        t.extend_from_slice(&sada.to_be_bytes());
        t.push(0);
        let mut r = Vec::new();
        for (typ, d) in roz {
            rozsirenie(&mut r, *typ, d);
        }
        s_dlzkou2(&mut t, &r);
        t
    }

    fn bezne() -> Vec<(u16, Vec<u8>)> {
        vec![
            (ROZ_RENEGOTIATION_INFO, vec![0]),
            (ROZ_EXTENDED_MASTER_SECRET, vec![]),
            (ROZ_EC_POINT_FORMATS, vec![1, 0]),
        ]
    }

    #[test]
    fn server_hello_tls12_rozbor_a_odmietnutia() {
        let relacia = [5u8; 32];
        let precitaj = |t: &[u8]| precitaj_server_hello(t, &relacia);
        let s = precitaj(&server_hello(TLS12, &[1; 32], &[9; 32], 0xcca9, &bezne())).unwrap();
        assert_eq!((s.sada, s.ems, s.alpn), (Sada::EcdsaChacha20Poly1305, true, None));
        let mut alpn = bezne();
        alpn.retain(|(t, _)| *t != ROZ_EXTENDED_MASTER_SECRET);
        alpn.push((ROZ_ALPN, b"\x00\x09\x08http/1.1".to_vec()));
        alpn.push((ROZ_SERVER_NAME, vec![]));
        let s = precitaj(&server_hello(TLS12, &[1; 32], &[], 0xc030, &alpn)).unwrap();
        assert_eq!((s.sada, s.ems, s.alpn.as_deref()), (Sada::RsaAes256Gcm, false, Some("http/1.1")));
        assert!(zvolil_tls12(&server_hello(TLS12, &[1; 32], &[], 0xc030, &alpn)).unwrap());
        let mut v13 = bezne();
        v13.push((ROZ_SUPPORTED_VERSIONS, vec![3, 4]));
        assert!(!zvolil_tls12(&server_hello(TLS12, &[1; 32], &[], 0x1301, &v13)).unwrap());
        let mut bez_rozsireni = server_hello(TLS12, &[1; 32], &[], 0xc02f, &[]);
        bez_rozsireni.truncate(bez_rozsireni.len() - 2);
        assert!(zvolil_tls12(&bez_rozsireni).unwrap());

        // ochrana proti zníženiu verzie – „DOWNGRD“ ‖ 01 aj ‖ 00, a pred kontrolou verzie
        for (verzia, posledny) in [(TLS12, 1u8), (TLS12, 0), (0x0302, 0)] {
            let mut n = [1u8; 32];
            n[24..31].copy_from_slice(b"DOWNGRD");
            n[31] = posledny;
            let e = precitaj(&server_hello(verzia, &n, &[], 0xcca9, &bezne())).unwrap_err();
            assert!(matches!(e, Chyba::Protokol(t) if t.contains("zníženiu")), "{e}");
        }
        let mut n = [1u8; 32];
        n[24..31].copy_from_slice(b"DOWNGRD");
        n[31] = 2;
        assert!(
            precitaj(&server_hello(TLS12, &n, &[], 0xcca9, &bezne())).is_ok(),
            "iný posledný bajt nie je značka"
        );

        let zle = |t: Vec<u8>| precitaj(&t).unwrap_err();
        assert!(matches!(zle(server_hello(0x0302, &[1; 32], &[], 0xcca9, &bezne())), Chyba::Nezhoda(_)));
        assert!(matches!(zle(server_hello(TLS12, &[1; 32], &relacia, 0xcca9, &bezne())), Chyba::Protokol(_)));
        for sada in [0x1301, 0xc013, 0x009c, 0xc009] {
            assert!(
                matches!(zle(server_hello(TLS12, &[1; 32], &[], sada, &bezne())), Chyba::Protokol(_)),
                "{sada:x}"
            );
        }
        let mut kompresia = server_hello(TLS12, &[1; 32], &[], 0xcca9, &bezne());
        kompresia[2 + 32 + 1 + 2] = 1;
        assert!(matches!(zle(kompresia), Chyba::Protokol(_)));
        assert!(matches!(zle(bez_rozsireni), Chyba::Nezhoda(_)), "bez renegotiation_info");
        let s_rozsirenim = |typ: u16, d: Vec<u8>| {
            let mut r: Vec<(u16, Vec<u8>)> = bezne().into_iter().filter(|(t, _)| *t != typ).collect();
            r.push((typ, d));
            server_hello(TLS12, &[1; 32], &[], 0xcca9, &r)
        };
        assert!(matches!(zle(s_rozsirenim(ROZ_RENEGOTIATION_INFO, vec![1, 0])), Chyba::Protokol(_)));
        assert!(matches!(zle(s_rozsirenim(ROZ_EXTENDED_MASTER_SECRET, vec![0])), Chyba::Protokol(_)));
        assert!(matches!(zle(s_rozsirenim(ROZ_EC_POINT_FORMATS, vec![1, 1])), Chyba::Protokol(_)));
        assert!(matches!(zle(s_rozsirenim(ROZ_ALPN, b"\x00\x03\x02h2".to_vec())), Chyba::Protokol(_)));
        assert!(matches!(zle(s_rozsirenim(35, vec![])), Chyba::Protokol(_)), "session_ticket neponúkol");
        assert!(matches!(zle(s_rozsirenim(51, vec![0, 0x1d])), Chyba::Protokol(_)), "key_share v TLS 1.2");
        let mut dvakrat = bezne();
        dvakrat.push((ROZ_EXTENDED_MASTER_SECRET, vec![]));
        assert!(matches!(zle(server_hello(TLS12, &[1; 32], &[], 0xcca9, &dvakrat)), Chyba::Protokol(_)));
    }

    /// H115: žiadny vstup zo siete nesmie spôsobiť pád – rozbory správ výmeny TLS 1.3 aj TLS 1.2 na každom
    /// skrátení a zmene každého bajtu platnej správy (4 spôsoby) a na pseudonáhodných vstupoch.
    #[test]
    fn poskodene_spravy_bez_padu() {
        use crate::tls::{HRR, ROZ_KEY_SHARE, ROZ_SUPPORTED_VERSIONS};
        let relacia = [5u8; 32];
        let x25519 = [&[0x00, 0x1d, 0, 32][..], &[7; 32]].concat();
        let v13 = vec![(ROZ_SUPPORTED_VERSIONS, vec![3, 4]), (ROZ_KEY_SHARE, x25519)];
        let hrr = vec![(ROZ_SUPPORTED_VERSIONS, vec![3, 4]), (ROZ_KEY_SHARE, vec![0, 0x17])];
        let mut alpn = bezne();
        alpn.push((ROZ_ALPN, b"\x00\x09\x08http/1.1".to_vec()));
        let mut ske = vec![NAMED_CURVE, 0x00, 0x1d, 32];
        ske.extend([7u8; 32]);
        ske.extend([0x04, 0x03, 0, 2, 1, 2]);
        let vzory = [
            server_hello(TLS12, &[1; 32], &[9; 32], 0xcca9, &alpn),
            server_hello(0x0303, &[1; 32], &relacia, 0x1301, &v13),
            server_hello(0x0303, &HRR, &relacia, 0x1301, &hrr),
            vec![0, 0, 10, 0, 0, 7, 1, 2, 3, 4, 5, 6, 7],
            vec![1, 1, 0, 2, 4, 3, 0, 0],
            ske,
        ];
        let kluc = VerejnyKluc { algoritmus: OID_EC.to_vec(), parametre: Vec::new(), kluc: b"ec".to_vec() };
        let vsetky = |t: &[u8]| {
            let _ = precitaj_server_hello(t, &relacia);
            let _ = zvolil_tls12(t);
            let _ = super::super::precitaj_server_hello(t, &relacia, crate::tls::SKUPINA_X25519);
            let _ = super::super::precitaj_hrr(t, &relacia, crate::tls::SKUPINA_X25519);
            let _ = precitaj_certifikaty(t);
            let _ = precitaj_ziadost(t);
            let _ = over_ske(t, Sada::EcdsaChacha20Poly1305, &kluc, &Skusobny, &[1; 32], &[2; 32]);
            let _ = varovanie(t);
            let _ = super::super::upozornenie(t);
        };
        for v in &vzory {
            vsetky(v);
            for i in 0..v.len() {
                vsetky(&v[..i]);
                for x in [0x01u8, 0x80, 0xff] {
                    let mut z = v.clone();
                    z[i] ^= x;
                    vsetky(&z);
                }
                let mut z = v.clone();
                z[i] = 0xff;
                vsetky(&z);
            }
        }
        // pseudonáhodné vstupy (lineárny kongruenčný generátor – opakovateľné)
        let mut x = 0x1234_5678u32;
        for n in 0..2000usize {
            let t: Vec<u8> = (0..n % 120)
                .map(|_| {
                    x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    (x >> 16) as u8
                })
                .collect();
            vsetky(&t);
        }
    }

    // ---- skúšobný server TLS 1.2 (vlastný kód podľa RFC 5246, RFC 8422, RFC 7627) ----

    /// Skúšobný overovač: „certifikát“ je meno kľúča (ec, rsa) a „podpis“ = HMAC-SHA256(meno, schéma ‖ správa) –
    /// overí, že klient podpisuje presne client_random ‖ server_random ‖ ServerECDHParams (RFC 8422 5.4).
    struct Skusobny;

    fn skusobny_podpis(kluc: &[u8], schema: u16, sprava: &[u8]) -> Vec<u8> {
        Hmac::<Sha256>::z(kluc, &[&schema.to_be_bytes()[..], sprava].concat())
    }

    impl Overovac for Skusobny {
        fn over_retaz(&self, retaz: &[Vec<u8>], meno: &str) -> Result<VerejnyKluc, String> {
            if meno != "skuska.orchidea" {
                return Err(format!("certifikát nepatrí menu {meno}"));
            }
            let algoritmus = match retaz[0].as_slice() {
                b"ec" => OID_EC,
                b"rsa" => OID_RSA,
                _ => return Err("neznámy certifikát".into()),
            };
            Ok(VerejnyKluc { algoritmus: algoritmus.to_vec(), parametre: Vec::new(), kluc: retaz[0].clone() })
        }
        fn over_podpis(&self, _: &VerejnyKluc, _: u16, _: &[u8], _: &[u8]) -> Result<(), String> {
            Err("TLS 1.3 sa tu neskúša".into())
        }
        fn over_podpis_tls12(
            &self,
            kluc: &VerejnyKluc,
            schema: u16,
            sprava: &[u8],
            podpis: &[u8],
        ) -> Result<(), String> {
            if rovnake(&skusobny_podpis(&kluc.kluc, schema, sprava), podpis) {
                Ok(())
            } else {
                Err("podpis nesedí".into())
            }
        }
    }

    /// Čo skúšobný server spraví (aj zle).
    #[derive(Debug, Clone, Copy)]
    struct Nastavenie {
        /// sada v ServerHello; 0 = prvá sada TLS 1.2 z ponuky klienta (server rešpektuje poradie klienta, H123)
        sada: u16,
        /// potvrdí extended_master_secret
        ems: bool,
        /// ServerHello.random končí „DOWNGRD“ ‖ 01
        zostup: bool,
        zly_podpis: bool,
        zly_finished: bool,
        /// pošle CertificateRequest
        ziada_certifikat: bool,
        /// HelloRequest počas výmeny aj po nej
        hello_request: bool,
        /// ServerHello bez renegotiation_info
        bez_ri: bool,
        /// podpisová schéma ServerKeyExchange (0 = podľa sady)
        schema: u16,
        /// skupina ECDHE v ServerKeyExchange
        skupina: u16,
        /// pokazený verejný kľúč servera (bod mimo krivky P-256 alebo P-384)
        zly_kluc: bool,
    }

    impl Nastavenie {
        fn sada(sada: u16) -> Nastavenie {
            Nastavenie {
                sada,
                ems: true,
                zostup: false,
                zly_podpis: false,
                zly_finished: false,
                ziada_certifikat: false,
                hello_request: false,
                bez_ri: false,
                schema: 0,
                skupina: SKUPINA_X25519,
                zly_kluc: false,
            }
        }
    }

    fn zaznam(typ: u8, obsah: &[u8]) -> Vec<u8> {
        let mut z = vec![typ, 3, 3];
        s_dlzkou2(&mut z, obsah);
        z
    }

    fn s_dlzkou3(v: &mut Vec<u8>, d: &[u8]) {
        v.extend_from_slice(&(d.len() as u32).to_be_bytes()[1..]);
        v.extend_from_slice(d);
    }

    /// Skúšobný server: úplná výmena TLS 1.2 a „ping“ → „pong“. Vráti, čo prijal po výmene, alebo upozornenie,
    /// ktorým klient výmenu ukončil („upozornenie 47“).
    fn server(mut tcp: TcpStream, n: Nastavenie) -> Result<String, String> {
        let chyba = |e: Chyba| e.to_string();
        let (mut od_klienta, mut klientovi) = vymena_servera(&mut tcp, n)?;

        // aplikačné dáta a upozornenia klienta
        let mut prijate = String::new();
        while !prijate.contains("ping") || (n.hello_request && !prijate.contains("varovanie 100")) {
            let (_, h, telo) = citaj_zaznam(&mut tcp).map_err(chyba)?;
            let (typ, d) = od_klienta.desifruj(&h, &telo).map_err(chyba)?;
            match (typ, d.as_slice()) {
                (ZAZNAM_UPOZORNENIE, [2, kod]) => return Err(format!("upozornenie {kod}")),
                (ZAZNAM_UPOZORNENIE, [1, kod]) => prijate.push_str(&format!("varovanie {kod} ")),
                (ZAZNAM_DATA, d) => prijate.push_str(&String::from_utf8_lossy(d)),
                _ => return Err("neočakávaný záznam klienta".into()),
            }
        }
        let mut von = klientovi.zasifruj(ZAZNAM_DATA, b"po");
        von.extend(klientovi.zasifruj(ZAZNAM_DATA, b""));
        von.extend(klientovi.zasifruj(ZAZNAM_DATA, b"ng"));
        von.extend(klientovi.zasifruj(ZAZNAM_UPOZORNENIE, &[1, 0]));
        tcp.write_all(&von).map_err(|e| e.to_string())?;
        Ok(prijate)
    }

    /// Výmena TLS 1.2 skúšobného servera (podľa `n` aj zle) – vráti kľúče prenosu (od klienta, klientovi).
    fn vymena_servera(mut tcp: &mut TcpStream, n: Nastavenie) -> Result<(Smer, Smer), String> {
        let chyba = |e: Chyba| e.to_string();
        let (typ, _, ch) = citaj_zaznam(&mut tcp).map_err(chyba)?;
        if typ != ZAZNAM_VYMENA || ch[0] != 1 {
            return Err("očakávaný ClientHello".into());
        }
        let klient: [u8; 32] = ch[6..38].try_into().unwrap();
        let mut n = n;
        if n.sada == 0 {
            n.sada = rozsirenia_ch(&ch[4..]).0.into_iter().find(|s| s >> 8 != 0x13).unwrap_or(0);
        }
        let sada = Sada::z12(n.sada);
        let hash = sada.map_or(Hash::S256, |s| s.hash());
        let mut prepis = Prepis::novy(hash);
        prepis.pridaj(&ch);

        // ServerHello, Certificate, ServerKeyExchange, [HelloRequest], [CertificateRequest], ServerHelloDone
        let mut server = [0x5au8; 32];
        if n.zostup {
            server[24..31].copy_from_slice(&ZOSTUP);
            server[31] = 1;
        }
        let mut roz = vec![(ROZ_EC_POINT_FORMATS, vec![1, 0]), (ROZ_ALPN, b"\x00\x09\x08http/1.1".to_vec())];
        if !n.bez_ri {
            roz.push((ROZ_RENEGOTIATION_INFO, vec![0]));
        }
        if n.ems {
            roz.push((ROZ_EXTENDED_MASTER_SECRET, vec![]));
        }
        let sh = sprava_vymeny(SERVER_HELLO, &server_hello(TLS12, &server, &[0x77; 32], n.sada, &roz));
        prepis.pridaj(&sh);
        let ecdsa = sada.is_none_or(|s| s.ecdsa());
        let meno_kluca: &[u8] = if ecdsa { b"ec" } else { b"rsa" };
        let mut zoznam = Vec::new();
        s_dlzkou3(&mut zoznam, meno_kluca);
        let mut cert = Vec::new();
        s_dlzkou3(&mut cert, &zoznam);
        let tajny = [0x33u8; 32];
        let tajny_p256 = p256::tajny_kluc(&[0x44; 40]);
        let tajny_p384 = p384::tajny_kluc(&[0x45; 56]);
        let mut verejny_servera = match n.skupina {
            SKUPINA_SECP256R1 => p256::verejny_kluc(&tajny_p256).to_vec(),
            SKUPINA_SECP384R1 => p384::verejny_kluc(&tajny_p384).to_vec(),
            _ => sklenik_korene::verejny_kluc(&tajny).to_vec(),
        };
        if n.zly_kluc {
            let i = verejny_servera.len() - 1;
            verejny_servera[i] ^= 1;
        }
        let mut parametre = vec![NAMED_CURVE];
        parametre.extend_from_slice(&n.skupina.to_be_bytes());
        parametre.push(verejny_servera.len() as u8);
        parametre.extend_from_slice(&verejny_servera);
        let schema = match n.schema {
            0 if ecdsa => 0x0403,
            0 => 0x0401,
            s => s,
        };
        let mut podpis = skusobny_podpis(meno_kluca, schema, &[&klient[..], &server, &parametre].concat());
        if n.zly_podpis {
            podpis[3] ^= 1;
        }
        let mut ske = parametre;
        ske.extend_from_slice(&schema.to_be_bytes());
        s_dlzkou2(&mut ske, &podpis);
        let mut let1 = [sprava_vymeny(CERTIFICATE, &cert), sprava_vymeny(SERVER_KEY_EXCHANGE, &ske)].concat();
        prepis.pridaj(&let1);
        if n.hello_request {
            // počas výmeny ho klient ignoruje a nepatrí do prepisu (RFC 5246 7.4.1.1)
            let1.extend_from_slice(&[HELLO_REQUEST, 0, 0, 0]);
        }
        if n.ziada_certifikat {
            let cr = sprava_vymeny(CERTIFICATE_REQUEST, &[1, 1, 0, 2, 4, 1, 0, 0]);
            prepis.pridaj(&cr);
            let1.extend(cr);
        }
        let shd = sprava_vymeny(SERVER_HELLO_DONE, &[]);
        prepis.pridaj(&shd);
        let1.extend(shd);
        // ServerHello s polovicou ďalších správ v jednom zázname, zvyšok v druhom (správa cez dva záznamy)
        let (a, b) = let1.split_at(let1.len() / 2);
        let mut von = zaznam(ZAZNAM_VYMENA, &[&sh[..], a].concat());
        von.extend(zaznam(ZAZNAM_VYMENA, b));
        tcp.write_all(&von).map_err(|e| e.to_string())?;

        // klient: [Certificate] ClientKeyExchange | ChangeCipherSpec | Finished
        let (typ, _, telo) = citaj_zaznam(&mut tcp).map_err(chyba)?;
        if typ == ZAZNAM_UPOZORNENIE {
            return Err(format!("upozornenie {}", telo[1]));
        }
        let cke = if n.ziada_certifikat {
            let (prazdny, cke) = telo.split_at(7);
            if prazdny != [CERTIFICATE, 0, 0, 3, 0, 0, 0] {
                return Err("klient neposlal prázdny Certificate".into());
            }
            cke
        } else {
            &telo[..]
        };
        let k = verejny_servera.len() as u8;
        if cke.len() != 5 + k as usize || cke[..5] != [CLIENT_KEY_EXCHANGE, 0, 0, k + 1, k] {
            return Err("ClientKeyExchange".into());
        }
        prepis.pridaj(&telo);
        let premaster = match n.skupina {
            SKUPINA_SECP256R1 => p256::spolocne_tajomstvo(&tajny_p256, &cke[5..]).map(|s| s.to_vec()),
            SKUPINA_SECP384R1 => p384::spolocne_tajomstvo(&tajny_p384, &cke[5..]).map(|s| s.to_vec()),
            _ => {
                sklenik_korene::spolocne_tajomstvo(&tajny, &cke[5..].try_into().unwrap()).map(|s| s.to_vec())
            }
        }
        .ok_or("neplatný kľúč klienta")?;
        let sada = sada.ok_or("sada mimo ponuky prešla")?;
        let hlavne = if n.ems {
            prf(hash, &premaster, b"extended master secret", &prepis.odtlacok(), 48)
        } else {
            prf(hash, &premaster, b"master secret", &[&klient[..], &server].concat(), 48)
        };
        let (mut od_klienta, mut klientovi) = kluce_prenosu(sada, &hlavne, &klient, &server);
        let (typ, _, telo) = citaj_zaznam(&mut tcp).map_err(chyba)?;
        if (typ, telo.as_slice()) != (ZAZNAM_CCS, &[1u8][..]) {
            return Err("ChangeCipherSpec klienta".into());
        }
        let (_, h, telo) = citaj_zaznam(&mut tcp).map_err(chyba)?;
        let (typ, fin) = od_klienta.desifruj(&h, &telo).map_err(chyba)?;
        let ocakavane =
            sprava_vymeny(FINISHED, &prf(hash, &hlavne, b"client finished", &prepis.odtlacok(), 12));
        if typ != ZAZNAM_VYMENA || fin != ocakavane {
            return Err("Finished klienta nesedí".into());
        }
        prepis.pridaj(&fin);

        // ChangeCipherSpec, Finished servera, [HelloRequest]
        let mut vd = prf(hash, &hlavne, b"server finished", &prepis.odtlacok(), 12);
        if n.zly_finished {
            vd[0] ^= 1;
        }
        let mut von = vec![ZAZNAM_CCS, 3, 3, 0, 1, 1];
        von.extend(klientovi.zasifruj(ZAZNAM_VYMENA, &sprava_vymeny(FINISHED, &vd)));
        if n.hello_request {
            von.extend(klientovi.zasifruj(ZAZNAM_VYMENA, &[HELLO_REQUEST, 0, 0, 0]));
        }
        tcp.write_all(&von).map_err(|e| e.to_string())?;
        Ok((od_klienta, klientovi))
    }

    /// Klient (tls::nadviaz – tá istá cesta ako HTTPS) proti skúšobnému serveru cez TCP na 127.0.0.1. Klient
    /// nesmie žiadať viac náhody, než HTTPS vopred načíta z jadra (`NAHODA_NAJVIAC`).
    fn spoj(n: Nastavenie) -> (Result<String, Chyba>, Result<String, String>) {
        spoj_hw(n, crate::tls::aes_v_hardveri())
    }

    /// Ako [`spoj`], poradie ponuky sád klienta podľa `aes_hw` (H123).
    fn spoj_hw(n: Nastavenie, aes_hw: bool) -> (Result<String, Chyba>, Result<String, String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = l.local_addr().unwrap();
        let vlakno = std::thread::spawn(move || {
            let (tcp, _) = l.accept().unwrap();
            tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            server(tcp, n)
        });
        let tcp = TcpStream::connect(adresa).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        // Windows: zavretý soket s neprečítanými dátami (zvyšok letu servera po odmietnutí) pošle RST a server
        // stratí už doručené upozornenie (os error 10054, CI 4. 12.) – kópia drží soket, kým ho nedočítame
        let kopia = tcp.try_clone().unwrap();
        let mut x = 0u8;
        let mut pouzite = 0;
        let mut nahoda = |b: &mut [u8]| {
            pouzite += b.len();
            for v in b {
                x = x.wrapping_mul(29).wrapping_add(71);
                *v = x;
            }
        };
        let klient = crate::tls::nadviaz_s(tcp, "skuska.orchidea", &Skusobny, &mut nahoda, aes_hw).and_then(
            |mut t| {
                assert!(t.sada.je_tls12());
                assert_eq!(t.alpn.as_deref(), Some("http/1.1"));
                t.write_all(b"ping")?;
                let mut odpoved = String::new();
                t.read_to_string(&mut odpoved)?;
                Ok(format!("{} {odpoved}", t.sada.meno()))
            },
        );
        // náhoda: 96 B ClientHello, ďalších 40 B (P-256) alebo 56 B (P-384), ak server zvolil krivku NIST
        let krivka = match n.skupina {
            SKUPINA_SECP256R1 => 40,
            SKUPINA_SECP384R1 => 56,
            _ => 0,
        };
        assert!(pouzite == 96 || pouzite == 96 + krivka, "{n:?}: náhoda {pouzite} B");
        assert!(pouzite <= NAHODA_NAJVIAC, "{n:?}: náhoda {pouzite} B > {NAHODA_NAJVIAC} B");
        let mut zvysok = Vec::new();
        let _ = (&kopia).read_to_end(&mut zvysok);
        (klient, vlakno.join().unwrap())
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna ani sokety TCP")]
    fn vymena_vsetky_sady_ems_a_ziadost_o_certifikat() {
        let (x, p, q) = (SKUPINA_X25519, SKUPINA_SECP256R1, SKUPINA_SECP384R1);
        for (sada, ems, ziada, hello, skupina) in [
            (0xcca9, true, false, false, x),
            (0xcca8, false, false, true, x),
            (0xc02b, true, true, true, x),
            (0xc02f, false, true, false, x),
            (0xc02c, true, true, false, x),
            (0xc030, false, false, true, x),
            (0xcca9, true, false, false, p),
            (0xc02f, false, true, true, p),
            (0xc030, true, false, false, p),
            (0xcca8, true, false, false, q),
            (0xc02b, false, true, true, q),
            (0xc02c, true, false, false, q),
        ] {
            let n = Nastavenie {
                ems,
                ziada_certifikat: ziada,
                hello_request: hello,
                skupina,
                ..Nastavenie::sada(sada)
            };
            let (k, s) = spoj(n);
            let k = k.unwrap_or_else(|e| panic!("{n:?}: {e}"));
            let meno = Sada::z12(sada).unwrap().meno();
            assert_eq!(k, format!("{meno} pong"), "{n:?}");
            let s = s.unwrap();
            assert!(s.starts_with("ping"), "{s}");
            // HelloRequest po výmene → varovanie no_renegotiation (RFC 5246 7.4.1.1)
            assert_eq!(s.contains("varovanie 100"), hello, "{s}");
        }
    }

    /// H123: skúšobný server TLS 1.2, ktorý rešpektuje poradie klienta, dostane s inštrukciami AES sadu
    /// ECDHE_ECDSA_WITH_AES_128_GCM_SHA256, bez nich ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256 – výmena aj dáta
    /// prejdú oboma.
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna ani sokety TCP")]
    fn vymena_podla_poradia_klienta() {
        for (hw, ocak) in [(true, Sada::EcdsaAes128Gcm), (false, Sada::EcdsaChacha20Poly1305)] {
            let (k, s) = spoj_hw(Nastavenie::sada(0), hw);
            assert_eq!(k.unwrap(), format!("{} pong", ocak.meno()), "aes_hw={hw}");
            assert!(s.unwrap().starts_with("ping"));
        }
    }

    /// ClientHello, ktorý `tls::nadviaz` skutočne pošle (zachytený na 127.0.0.1) – telo správy bez hlavičky.
    fn zachyt_client_hello() -> Vec<u8> {
        zachyt_client_hello_hw(crate::tls::aes_v_hardveri())
    }

    /// Ako [`zachyt_client_hello`], poradie ponuky sád podľa `aes_hw` (H123).
    fn zachyt_client_hello_hw(aes_hw: bool) -> Vec<u8> {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresa = l.local_addr().unwrap();
        let vlakno = std::thread::spawn(move || {
            let (mut tcp, _) = l.accept().unwrap();
            citaj_zaznam(&mut tcp).unwrap().2
        });
        let tcp = TcpStream::connect(adresa).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut nahoda = |b: &mut [u8]| b.fill(7);
        assert!(crate::tls::nadviaz_s(tcp, "skuska.orchidea", &Skusobny, &mut nahoda, aes_hw).is_err());
        let ch = vlakno.join().unwrap();
        assert_eq!(ch[0], 1);
        ch[4..].to_vec()
    }

    /// Rozšírenia ClientHello: (typ, údaje).
    fn rozsirenia_ch(ch: &[u8]) -> (Vec<u16>, Vec<(u16, Vec<u8>)>) {
        let mut c = Citac::novy(ch);
        c.bajty(2 + 32).unwrap();
        c.vektor1().unwrap();
        let sady = c.vektor2().unwrap().chunks(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect();
        c.vektor1().unwrap();
        let mut r = Citac::novy(c.vektor2().unwrap());
        let mut v = Vec::new();
        while !r.koniec() {
            let t = r.u16().unwrap();
            v.push((t, r.vektor2().unwrap().to_vec()));
        }
        (sady, v)
    }

    /// Ponuka TLS 1.2 v skutočnom ClientHello (RFC 5246 7.4.1.2, RFC 8446 4.2.1, RFC 7627 5.1, RFC 5746 3.4,
    /// RFC 8422 5.1.2).
    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna ani sokety TCP")]
    fn client_hello_ponuka_tls12() {
        // H123: poradie podľa hardvéru – bez inštrukcií AES ChaCha20 prvá, s nimi AES-128-GCM, AES-256-GCM, ChaCha20
        for (hw, ocak) in [
            (false, [0xcca9, 0xcca8, 0xc02b, 0xc02f, 0xc02c, 0xc030]),
            (true, [0xc02b, 0xc02f, 0xc02c, 0xc030, 0xcca9, 0xcca8]),
        ] {
            let sady = rozsirenia_ch(&zachyt_client_hello_hw(hw)).0;
            let tls12: Vec<u16> = sady.iter().copied().filter(|s| s >> 8 != 0x13).collect();
            assert_eq!(tls12, ocak, "len ECDHE + AEAD, pri každej šifre ECDSA pred RSA; aes_hw={hw}");
            assert_eq!(sady.iter().take_while(|s| *s >> 8 == 0x13).count(), 3, "sady TLS 1.3 sú prvé");
            assert_eq!(ponuka(hw).map(|s| s as u16), ocak);
        }
        let (sady, roz) = rozsirenia_ch(&zachyt_client_hello());
        assert_eq!(&sady[3..], ponuka(crate::tls::aes_v_hardveri()).map(|s| s as u16), "bez vstrekovania");
        let hodnota = |t: u16| roz.iter().find(|(x, _)| *x == t).map(|(_, d)| d.clone());
        assert_eq!(hodnota(ROZ_SUPPORTED_VERSIONS).unwrap(), [4, 3, 4, 3, 3], "TLS 1.3, potom TLS 1.2");
        assert_eq!(hodnota(ROZ_EXTENDED_MASTER_SECRET).unwrap(), b"");
        assert_eq!(hodnota(ROZ_RENEGOTIATION_INFO).unwrap(), [0]);
        assert_eq!(hodnota(ROZ_EC_POINT_FORMATS).unwrap(), [1, 0]);
        let podpisy = hodnota(13).unwrap();
        for schema in [0x0403u16, 0x0804, 0x0401, 0x0501, 0x0601] {
            assert!(podpisy.chunks(2).any(|x| x == schema.to_be_bytes()), "{schema:04x}");
        }
        assert!(hodnota(0).is_some(), "SNI");
    }

    // ---- nezávislý rozhodca: openssl s_server (len ako čierna skrinka) ----

    /// Spustí program v priečinku; `false`, ak sa nedá spustiť alebo zlyhá.
    fn prikaz(d: &std::path::Path, args: &[&str]) -> bool {
        std::process::Command::new(args[0])
            .args(&args[1..])
            .current_dir(d)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Jednorazové certifikáty pre skuska.orchidea podpísané samy sebou (overenie ich má ako koreň): P-256, P-384,
    /// RSA 2048.
    fn certifikaty_openssl(d: &std::path::Path) -> Vec<Vec<u8>> {
        let mut korene = Vec::new();
        for (meno, kluc) in [("ec256", "P-256"), ("ec384", "P-384"), ("rsa", "")] {
            let mut args =
                vec!["openssl", "req", "-x509", "-noenc", "-days", "2", "-subj", "/CN=skuska.orchidea"];
            let (k, pem, der) = (format!("{meno}.key"), format!("{meno}.pem"), format!("{meno}.der"));
            let krivka = format!("ec_paramgen_curve:{kluc}");
            if kluc.is_empty() {
                args.extend(["-newkey", "rsa:2048"]);
            } else {
                args.extend(["-newkey", "ec", "-pkeyopt", &krivka]);
            }
            args.extend(["-addext", "subjectAltName=DNS:skuska.orchidea"]);
            args.extend(["-addext", "basicConstraints=critical,CA:FALSE"]);
            args.extend([
                "-addext",
                "keyUsage=critical,digitalSignature",
                "-addext",
                "extendedKeyUsage=serverAuth",
            ]);
            args.extend(["-keyout", &k, "-out", &pem]);
            assert!(prikaz(d, &args), "{args:?}");
            assert!(prikaz(d, &["openssl", "x509", "-in", &pem, "-outform", "DER", "-out", &der]));
            korene.push(std::fs::read(d.join(der)).unwrap());
        }
        korene
    }

    /// TLS 1.2 proti openssl s_server: všetky sady, ECDHE s X25519, secp256r1 aj secp384r1 (server len s P-256,
    /// resp. P-384), RSA-PSS, PKCS #1 v1.5, ECDSA SHA-384 kľúčom P-256 aj ECDSA SHA-256 kľúčom P-384
    /// v ServerKeyExchange, extended master secret zapnutý aj vypnutý (konfigurácia openssl), server s TLS 1.3 →
    /// TLS 1.3, cudzie meno → odmietnutie. Certifikát ECDSA: v TLS 1.2 obmedzuje supported_groups aj krivku
    /// certifikátu (RFC 8422 5.1, 5.3) – krivku, ktorú ClientHello neponúka, server musí odmietnuť
    /// (handshake_failure); ponúknutá (P-256, P-384) musí prejsť. Skúška sa riadi skutočným ClientHello.
    #[test]
    #[ignore = "rozhodca: program openssl – v CI `cargo test -p orchidea-siet -- --ignored`"]
    fn tls12_proti_openssl_s_server() {
        use std::process::{Command, Stdio};
        if !prikaz(&std::env::temp_dir(), &["openssl", "version"]) {
            println!("TLS12 rozhodca: program openssl chýba – skúška preskočená");
            return;
        }
        let skupiny: Vec<u16> = rozsirenia_ch(&zachyt_client_hello())
            .1
            .into_iter()
            .find(|(t, _)| *t == 10)
            .map(|(_, d)| d[2..].chunks(2).map(|x| u16::from_be_bytes([x[0], x[1]])).collect())
            .unwrap();
        let d = std::env::temp_dir().join(format!("orchidea-tls12-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let korene = certifikaty_openssl(&d);
        std::fs::write(
            d.join("bez-ems.cnf"),
            "openssl_conf = orchidea\n[orchidea]\nssl_conf = ssl\n[ssl]\nsystem_default = predvolene\n\
             [predvolene]\nOptions = -ExtendedMasterSecret\n",
        )
        .unwrap();
        let bez_ems = d.join("bez-ems.cnf").to_string_lossy().into_owned();
        let teraz =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let (overenie, zle) = crate::x509::Overenie::nove(&korene, teraz);
        assert_eq!(zle, 0);
        let pripoj = |navyse: &[&str], list: &str, meno: &str, konfiguracia: Option<&str>| {
            let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            let mut prikaz = Command::new("openssl");
            prikaz
                .args(["s_server", "-www", "-naccept", "1", "-accept", &format!("127.0.0.1:{port}")])
                .args(["-cert", &format!("{list}.pem"), "-key", &format!("{list}.key")])
                .args(navyse)
                .current_dir(&d)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Some(k) = konfiguracia {
                prikaz.env("OPENSSL_CONF", k);
            }
            let mut server = prikaz.spawn().unwrap();
            let tcp = (0..50)
                .find_map(|_| {
                    std::thread::sleep(Duration::from_millis(100));
                    TcpStream::connect(("127.0.0.1", port)).ok()
                })
                .expect("s_server neodpovedá");
            tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut zasoba = crate::http::nahoda_jadra(NAHODA_NAJVIAC).unwrap().into_iter();
            let mut nahoda = |b: &mut [u8]| b.iter_mut().for_each(|x| *x = zasoba.next().unwrap_or(0));
            let v = crate::tls::nadviaz(tcp, meno, &overenie, &mut nahoda).and_then(|mut t| {
                t.write_all(b"GET / HTTP/1.0\r\n\r\n")?;
                let mut odpoved = String::new();
                t.read_to_string(&mut odpoved)?;
                let _ = t.zavri();
                Ok((t.sada, odpoved))
            });
            let _ = server.kill();
            let _ = server.wait();
            v
        };
        let mut zle = Vec::new();
        let (x, p, q) = ("X25519", "P-256", "P-384");
        for (sada, list, nazov, sigalgs, ems, ecdhe) in [
            (Sada::EcdsaChacha20Poly1305, "ec256", "ECDHE-ECDSA-CHACHA20-POLY1305", None, true, x),
            (Sada::RsaChacha20Poly1305, "rsa", "ECDHE-RSA-CHACHA20-POLY1305", None, true, x),
            (Sada::RsaChacha20Poly1305, "rsa", "ECDHE-RSA-CHACHA20-POLY1305", None, false, p),
            (Sada::EcdsaAes128Gcm, "ec256", "ECDHE-ECDSA-AES128-GCM-SHA256", None, false, x),
            (Sada::EcdsaAes128Gcm, "ec256", "ECDHE-ECDSA-AES128-GCM-SHA256", None, true, p),
            (Sada::RsaAes128Gcm, "rsa", "ECDHE-RSA-AES128-GCM-SHA256", Some("RSA+SHA256"), true, p),
            (Sada::EcdsaAes256Gcm, "ec256", "ECDHE-ECDSA-AES256-GCM-SHA384", Some("ECDSA+SHA384"), true, x),
            (Sada::EcdsaAes256Gcm, "ec384", "ECDHE-ECDSA-AES256-GCM-SHA384", None, true, x),
            (Sada::EcdsaChacha20Poly1305, "ec384", "ECDHE-ECDSA-CHACHA20-POLY1305", None, false, q),
            (Sada::EcdsaAes128Gcm, "ec384", "ECDHE-ECDSA-AES128-GCM-SHA256", Some("ECDSA+SHA256"), true, q),
            (Sada::EcdsaAes256Gcm, "ec256", "ECDHE-ECDSA-AES256-GCM-SHA384", None, true, q),
            (Sada::RsaAes256Gcm, "rsa", "ECDHE-RSA-AES256-GCM-SHA384", None, true, q),
            (Sada::RsaAes256Gcm, "rsa", "ECDHE-RSA-AES256-GCM-SHA384", Some("RSA+SHA384"), false, x),
            (Sada::RsaAes256Gcm, "rsa", "ECDHE-RSA-AES256-GCM-SHA384", Some("RSA-PSS+SHA512"), true, p),
        ] {
            let mut navyse = vec!["-tls1_2", "-cipher", nazov, "-groups", ecdhe];
            if let Some(a) = sigalgs {
                navyse.extend(["-sigalgs", a]);
            }
            let v = pripoj(&navyse, list, "skuska.orchidea", (!ems).then_some(bez_ems.as_str()));
            let opis =
                format!("{nazov} {list} ECDHE={ecdhe} podpis={} ems={ems}", sigalgs.unwrap_or("predvolený"));
            let krivka = match list {
                "ec256" => Some(0x0017),
                "ec384" => Some(0x0018),
                _ => None,
            };
            match (v, krivka) {
                (Ok((s, odpoved)), _) => {
                    println!("TLS12 {opis}: {}", s.meno());
                    let ems_text = format!("Extended master secret: {}", if ems { "yes" } else { "no" });
                    if s != sada || !odpoved.starts_with("HTTP/1.0 200 ok") || !odpoved.contains("TLSv1.2") {
                        zle.push(format!("{opis}: {} {odpoved}", s.meno()));
                    } else if !odpoved.contains(nazov) || !odpoved.contains(&ems_text) {
                        zle.push(format!("{opis}: server hlási inú sadu alebo EMS: {odpoved}"));
                    }
                }
                (Err(Chyba::Upozornenie(40)), Some(k)) if !skupiny.contains(&k) => {
                    println!(
                        "TLS12 {opis}: handshake_failure – ClientHello neponúka krivku 0x{k:04x} (RFC 8422 5.1)"
                    );
                }
                (Err(e), _) => zle.push(format!("{opis}: {e}")),
            }
        }
        // server s TLS 1.3 aj 1.2 → TLS 1.3 (žiadne zníženie)
        match pripoj(&[], "rsa", "skuska.orchidea", None) {
            Ok((s, _)) if !s.je_tls12() => println!("TLS12 server s TLS 1.3: {}", s.meno()),
            v => zle.push(format!("server s TLS 1.3 nedal TLS 1.3: {:?}", v.map(|(s, _)| s))),
        }
        // cudzie meno → overenie certifikátu zlyhá aj v TLS 1.2
        match pripoj(&["-tls1_2"], "rsa", "iny.orchidea", None) {
            Err(Chyba::Overenie(t)) if t.contains("nepatrí menu") => {
                println!("TLS12 cudzie meno: odmietnuté")
            }
            v => zle.push(format!("cudzie meno: {:?}", v.map(|(s, _)| s))),
        }
        let _ = std::fs::remove_dir_all(&d);
        assert!(zle.is_empty(), "{zle:#?}");
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI nemá vlákna ani sokety TCP")]
    fn vymena_odmietnutia() {
        let pripad = |n: Nastavenie| {
            let (k, s) = spoj(n);
            (k.expect_err("klient musí výmenu odmietnuť"), s.expect_err("server dostane upozornenie"))
        };
        // ochrana proti zníženiu verzie → illegal_parameter (RFC 8446 4.1.3)
        let (k, s) = pripad(Nastavenie { zostup: true, ..Nastavenie::sada(0xcca9) });
        assert!(matches!(&k, Chyba::Protokol(t) if t.contains("zníženiu")), "{k}");
        assert_eq!(s, "upozornenie 47");
        // zlý podpis ServerKeyExchange → decrypt_error
        let (k, s) = pripad(Nastavenie { zly_podpis: true, ..Nastavenie::sada(0xc02f) });
        assert!(matches!(&k, Chyba::Overenie(t) if t.contains("ServerKeyExchange")), "{k}");
        assert_eq!(s, "upozornenie 51");
        // schéma podpisu nesedí so sadou (RSA PKCS #1 pri ECDHE_ECDSA)
        let (k, s) = pripad(Nastavenie { schema: 0x0401, ..Nastavenie::sada(0xc02b) });
        assert!(matches!(&k, Chyba::Overenie(t) if t.contains("schéma 0x0401")), "{k}");
        assert_eq!(s, "upozornenie 51");
        // zlý Finished servera → decrypt_error, už zašifrované kľúčmi klienta
        let (k, s) = pripad(Nastavenie { zly_finished: true, ..Nastavenie::sada(0xc02c) });
        assert!(matches!(k, Chyba::ZlaVymena), "{k}");
        assert_eq!(s, "upozornenie 51");
        // sada, ktorú klient neponúkol (ECDHE_RSA_WITH_AES_128_CBC_SHA)
        let (k, s) = pripad(Nastavenie::sada(0xc013));
        assert!(matches!(&k, Chyba::Protokol(t) if t.contains("mimo ponuky")), "{k}");
        assert_eq!(s, "upozornenie 47");
        // server bez renegotiation_info (RFC 5746) → handshake_failure
        let (k, s) = pripad(Nastavenie { bez_ri: true, ..Nastavenie::sada(0xcca8) });
        assert!(matches!(&k, Chyba::Nezhoda(t) if t.contains("5746")), "{k}");
        assert_eq!(s, "upozornenie 40");
        // kľúč secp256r1 servera mimo krivky (SEC 1 v2 3.2.2.1) → illegal_parameter
        let (k, s) =
            pripad(Nastavenie { skupina: SKUPINA_SECP256R1, zly_kluc: true, ..Nastavenie::sada(0xc02b) });
        assert!(matches!(&k, Chyba::Protokol(t) if t.contains("secp256r1")), "{k}");
        assert_eq!(s, "upozornenie 47");
        // kľúč secp384r1 servera mimo krivky → illegal_parameter
        let (k, s) =
            pripad(Nastavenie { skupina: SKUPINA_SECP384R1, zly_kluc: true, ..Nastavenie::sada(0xc030) });
        assert!(matches!(&k, Chyba::Protokol(t) if t.contains("secp384r1")), "{k}");
        assert_eq!(s, "upozornenie 47");
        // skupina, ktorú klient neponúkol (secp521r1) → illegal_parameter
        let (k, s) = pripad(Nastavenie { skupina: 0x0019, ..Nastavenie::sada(0xc02f) });
        assert!(matches!(&k, Chyba::Protokol(t) if t.contains("mimo ponuky")), "{k}");
        assert_eq!(s, "upozornenie 47");
    }

    // ---- H54: HTTPS s trvalými spojeniami (bazén) proti skúšobnému serveru TLS 1.2 ----

    /// Skúšobný server HTTPS: výmena TLS 1.2 ([`vymena_servera`], ECDHE X25519 + ChaCha20-Poly1305 – prvá sada
    /// ponuky klienta), potom požiadavky HTTP/1.1 za sebou na tom istom spojení – každá dostane `telo`
    /// s `Content-Length`; po požiadavke s `Connection: close` close_notify a koniec. Vráti port a počet výmen TLS.
    fn server_https(telo: Vec<u8>) -> (u16, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let vymen = std::sync::Arc::new(AtomicUsize::new(0));
        let v = vymen.clone();
        std::thread::spawn(move || {
            for tcp in l.incoming().flatten() {
                let (v, telo) = (v.clone(), telo.clone());
                std::thread::spawn(move || {
                    let mut tcp = tcp;
                    let Ok((mut od_klienta, mut klientovi)) =
                        vymena_servera(&mut tcp, Nastavenie::sada(0xcca9))
                    else {
                        return;
                    };
                    v.fetch_add(1, Ordering::SeqCst);
                    let mut prijate = Vec::new();
                    loop {
                        while let Some(k) = prijate.windows(4).position(|w| w == b"\r\n\r\n") {
                            let z: Vec<u8> = prijate.drain(..k + 4).collect();
                            let zavriet = String::from_utf8_lossy(&z)
                                .to_ascii_lowercase()
                                .contains("connection: close");
                            let mut o = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", telo.len())
                                .into_bytes();
                            o.extend_from_slice(&telo);
                            let mut von = Vec::new();
                            for kus in o.chunks(16 * 1024) {
                                von.extend(klientovi.zasifruj(ZAZNAM_DATA, kus));
                            }
                            if zavriet {
                                von.extend(klientovi.zasifruj(ZAZNAM_UPOZORNENIE, &[1, 0]));
                            }
                            if tcp.write_all(&von).is_err() || zavriet {
                                return;
                            }
                        }
                        let Ok((_, h, z)) = citaj_zaznam(&mut tcp) else { return };
                        match od_klienta.desifruj(&h, &z) {
                            Ok((ZAZNAM_DATA, d)) => prijate.extend_from_slice(&d),
                            _ => return,
                        }
                    }
                });
            }
        });
        (port, vymen)
    }

    /// H115: skúšobný server HTTPS (TLS 1.2 ako [`server_https`]) s telom „do konca spojenia“ (bez Content-Length
    /// aj kúskov) – na každom spojení jedna požiadavka, potom close_notify (ak `close_notify`) a koniec TCP.
    fn server_https_do_konca(telo: &'static [u8], close_notify: bool) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for tcp in l.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut tcp = tcp;
                    let Ok((mut od_klienta, mut klientovi)) =
                        vymena_servera(&mut tcp, Nastavenie::sada(0xcca9))
                    else {
                        return;
                    };
                    let mut prijate = Vec::new();
                    while !prijate.windows(4).any(|w| w == b"\r\n\r\n") {
                        let Ok((_, h, z)) = citaj_zaznam(&mut tcp) else { return };
                        match od_klienta.desifruj(&h, &z) {
                            Ok((ZAZNAM_DATA, d)) => prijate.extend_from_slice(&d),
                            _ => return,
                        }
                    }
                    let mut o = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_vec();
                    o.extend_from_slice(telo);
                    let mut von = klientovi.zasifruj(ZAZNAM_DATA, &o);
                    if close_notify {
                        von.extend(klientovi.zasifruj(ZAZNAM_UPOZORNENIE, &[1, 0]));
                    }
                    let _ = tcp.write_all(&von);
                    let _ = tcp.shutdown(std::net::Shutdown::Write);
                });
            }
        });
        port
    }

    /// H115 (nález H113): HTTPS – telo do konca spojenia bez close_notify je neúplné (útočník na ceste mohol
    /// spojenie ukončiť skôr – RFC 9112 9.8) → chyba `UnexpectedEof`; s close_notify celé. Cez bazén
    /// (`bazen::ziadaj`) aj bez neho (`http::stiahni_s` – `ziadaj_raz`).
    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn https_telo_do_konca_bez_close_notify() {
        use crate::bazen::{self, Bazen};
        use crate::http::{Metoda, Url};
        let b: &'static Bazen =
            Box::leak(Box::new(Bazen::novy(bazen::NA_HOSTITELA, bazen::SPOLU, bazen::NECINNOST)));
        let n = crate::http::Nastavenie { overenie: Some(&Skusobny), ..Default::default() };
        for close_notify in [true, false] {
            let port = server_https_do_konca(b"cely zoznam", close_notify);
            let adresa = format!("https://skuska.orchidea:{port}/zoznam.m3u");
            let u = Url::rozober(&adresa).unwrap();
            let mut o = bazen::ziadaj(b, Metoda::Get, &u, &[], None, &mut na_miestny, &n).unwrap();
            assert_eq!(o.telo.ramec(), crate::http::Ramec::DoKonca);
            let r = o.telo.cele(100);
            let mut o = crate::http::stiahni_s(&adresa, &[], &mut na_miestny, n).unwrap();
            let r2 = o.telo.cele(100);
            for r in [r, r2] {
                if close_notify {
                    assert_eq!(r.unwrap(), b"cely zoznam");
                } else {
                    assert_eq!(r.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
                }
            }
        }
    }

    /// Preklad mena skúšobného servera na 127.0.0.1.
    fn na_miestny(_: &str) -> Result<Vec<std::net::IpAddr>, crate::http::Chyba> {
        Ok(vec![std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)])
    }

    #[test]
    #[cfg_attr(target_os = "wasi", ignore = "WASI nemá sokety TCP ani vlákna")]
    fn https_bazen_desat_poziadaviek_jedna_vymena() {
        use crate::bazen::{self, Bazen};
        use crate::http::{Metoda, Url};
        let (port, vymen) = server_https(b"plagat".to_vec());
        let b: &'static Bazen =
            Box::leak(Box::new(Bazen::novy(bazen::NA_HOSTITELA, bazen::SPOLU, bazen::NECINNOST)));
        let n = crate::http::Nastavenie { overenie: Some(&Skusobny), ..Default::default() };
        for k in 0..10 {
            let u = Url::rozober(&format!("https://skuska.orchidea:{port}/p{k}.jpg")).unwrap();
            let mut o = bazen::ziadaj(b, Metoda::Get, &u, &[], None, &mut na_miestny, &n).unwrap();
            assert_eq!(o.telo.cele(100).unwrap(), b"plagat");
            assert_eq!(o.znova, k > 0, "požiadavka {k}");
        }
        assert_eq!(vymen.load(std::sync::atomic::Ordering::SeqCst), 1, "10 požiadaviek HTTPS = 1 výmena TLS");
        assert_eq!(b.stav(), bazen::StavBazena { nove: 1, znova: 9, zahodene: 0 });
        // https:// bez overovača ani znovu použité spojenie nedostane
        let u = Url::rozober(&format!("https://skuska.orchidea:{port}/x")).unwrap();
        let bez = crate::http::Nastavenie::default();
        let e = bazen::ziadaj(b, Metoda::Get, &u, &[], None, &mut na_miestny, &bez).unwrap_err();
        assert!(matches!(e.chyba, crate::http::Chyba::Zabezpecene(_)));
    }

    /// Meranie (len informatívne, x86): 100 malých GET cez HTTPS (TLS 1.2, ECDHE X25519, ChaCha20-Poly1305;
    /// overenie servera skúšobné – bez reťaze certifikátov a podpisu ECDSA/RSA, skutočná výmena je drahšia) – nové
    /// spojenie a výmena pre každú (`Connection: close`, ako pred H54) a cez bazén.
    /// `cargo test -p orchidea-siet --release -- --ignored --nocapture meranie`
    #[test]
    #[ignore = "meranie – spúšťa sa ručne"]
    fn meranie_100_get_https() {
        use crate::bazen::{self, Bazen};
        use crate::http::{Metoda, Url};
        let (port, vymen) = server_https(vec![b'p'; 2048]);
        let u = Url::rozober(&format!("https://skuska.orchidea:{port}/plagat.jpg")).unwrap();
        let n = crate::http::Nastavenie { overenie: Some(&Skusobny), ..Default::default() };
        let t = std::time::Instant::now();
        for _ in 0..100 {
            let mut o = crate::http::ziadaj_raz(&u, &[], &mut na_miestny, &n).unwrap();
            assert_eq!(o.telo.cele(1 << 20).unwrap().len(), 2048);
        }
        let pred = t.elapsed();
        let b: &'static Bazen =
            Box::leak(Box::new(Bazen::novy(bazen::NA_HOSTITELA, bazen::SPOLU, bazen::NECINNOST)));
        let t = std::time::Instant::now();
        for _ in 0..100 {
            let mut o = bazen::ziadaj(b, Metoda::Get, &u, &[], None, &mut na_miestny, &n).unwrap();
            assert_eq!(o.telo.cele(1 << 20).unwrap().len(), 2048);
        }
        let po = t.elapsed();
        println!(
            "H54 meranie HTTPS 100× GET 2 KiB: pred {:.1} ms ({:.0} µs/ks), bazén {:.1} ms ({:.0} µs/ks), výmen TLS {}",
            pred.as_secs_f64() * 1e3,
            pred.as_secs_f64() * 1e4,
            po.as_secs_f64() * 1e3,
            po.as_secs_f64() * 1e4,
            vymen.load(std::sync::atomic::Ordering::SeqCst)
        );
        assert_eq!(b.stav().nove, 1);
    }

    /// H59 meranie (len informatívne, x86): 20 strán katalógu doplnku (≈ 15 KiB JSON) cez HTTPS – nové spojenie
    /// a výmena TLS pre každú (ako pred H59 v klientoch IPTV a Doplnkov) a cez bazén (`PrenosSiete` doplnkov aj IPTV
    /// volá práve [`crate::bazen::ziadaj`]). Skúšobný server TLS 1.2, overenie bez reťaze certifikátov.
    /// `cargo test -p orchidea-siet --lib -- --ignored --nocapture meranie_20`
    #[test]
    #[ignore = "meranie – spúšťa sa ručne"]
    fn meranie_20_stran_katalogu_https() {
        use crate::bazen::{self, Bazen};
        use crate::http::{Metoda, Url};
        let (port, vymen) = server_https(vec![b'k'; 15 * 1024]);
        let u = Url::rozober(&format!("https://skuska.orchidea:{port}/catalog/movie/top.json")).unwrap();
        let n = crate::http::Nastavenie { overenie: Some(&Skusobny), ..Default::default() };
        let cas = |b: &'static Bazen| {
            let t = std::time::Instant::now();
            for _ in 0..20 {
                let mut o = bazen::ziadaj(b, Metoda::Get, &u, &[], None, &mut na_miestny, &n).unwrap();
                assert_eq!(o.telo.cele(1 << 20).unwrap().len(), 15 * 1024);
            }
            (t.elapsed(), b.stav())
        };
        let (pred, s_pred) = cas(Box::leak(Box::new(Bazen::novy(0, 0, bazen::NECINNOST))));
        let (po, s_po) =
            cas(Box::leak(Box::new(Bazen::novy(bazen::NA_HOSTITELA, bazen::SPOLU, bazen::NECINNOST))));
        println!(
            "H59 meranie HTTPS 20 strán katalógu (15 KiB): pred {:.1} ms (nové {}), bazén {:.1} ms (nové {}, znova {}), \
             výmen TLS {}",
            pred.as_secs_f64() * 1e3,
            s_pred.nove,
            po.as_secs_f64() * 1e3,
            s_po.nove,
            s_po.znova,
            vymen.load(std::sync::atomic::Ordering::SeqCst)
        );
        assert_eq!((s_pred.nove, s_po.nove, s_po.znova), (20, 1, 19));
    }
}
