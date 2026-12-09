//! Bloková šifra AES-128 a AES-256 podľa **FIPS 197** (šifrovanie aj dešifrovanie), autentizované šifrovanie GCM podľa
//! **NIST SP 800-38D** a dešifrovanie CBC s výplňou PKCS #7 (**NIST SP 800-38A**, RFC 5652 – segmenty HLS).
//!
//! **H56 – tri cesty výpočtu ([`Cesta`]), rovnaké výsledky (skúšky na tých istých vektoroch):**
//! - **softvér** všade (aj 32-bitové ARM a WASM): bitslicing (bitové rezy) štyroch blokov naraz s vynechaným
//!   ShiftRows (Käsper–Schwabe CHES 2009, Adomnicai–Peyrin TCHES 2021, S-box obvodom Boyara a Peraltu – modul
//!   `rezy`) a GHASH násobením bez prenosu cez celočíselné násobenie s medzerami (modul `ghash`);
//! - **ARMv8 Crypto** (AESE/AESMC, AESD/AESIMC, PMULL) na aarch64, keď ich jadro hlási (Amlogic S905X3 – Cortex-A55,
//!   BCM2712 – RPi 5 Cortex-A76); RPi 3 (BCM2837) a RPi 4/400 (BCM2711) ich nemajú → softvér. Rozšírenie je pri
//!   Cortex-A53/A55/A72/A76 voliteľné (licencia výrobcu čipu); prehľad dosiek: sbc-bench „ARMv8 Crypto
//!   Extensions“ (T. Kaiser), Raspberry Pi „Security architecture“ (BCM2712 má zrýchlenie AES, pre BCM2837 odporúča
//!   Adiantum). Rozhoduje vždy jadro za behu (`HWCAP_AES`, `HWCAP_PMULL`); na krabičke to ukáže `aes_hw` v riadku
//!   `FILM_SIET`;
//! - **AES-NI a PCLMULQDQ** na x86-64 (PC, CI, zberač).
//!
//! **Konštantný čas:** žiadna tabuľka indexovaná tajným bajtom (útok cez vyrovnávaciu pamäť procesora), žiadna
//! vetva podľa kľúča či údajov. Pôvodná pomalá implementácia (S-box umocnením po bajtoch, GHASH po bitoch) ostala
//! len ako nezávislá referencia v skúškach (`referencia`).

use crate::rovnake;

#[cfg(target_arch = "aarch64")]
mod arm;
mod ghash;
#[cfg(test)]
mod referencia;
mod rezy;
mod schopnosti;
#[cfg(target_arch = "x86_64")]
mod x86;

/// Cesta výpočtu AES a GHASH (H56).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cesta {
    /// softvér v konštantnom čase (bitové rezy, GHASH násobením s medzerami) – všade
    Softver,
    /// inštrukcie ARMv8 Cryptographic Extension (AESE/AESMC, AESD/AESIMC, PMULL) – aarch64
    Arm,
    /// AES-NI a PCLMULQDQ – x86-64
    X86,
}

impl Cesta {
    /// Všetky cesty (na skúšky a meranie – dostupnosť [`Cesta::dostupna`]).
    pub const VSETKY: [Cesta; 3] = [Cesta::Softver, Cesta::Arm, Cesta::X86];

    /// Najrýchlejšia cesta tohto procesora (zistená raz za proces).
    pub fn zistena() -> Cesta {
        schopnosti::zistena()
    }

    /// Dá sa cesta na tomto procesore použiť? Softvér vždy.
    pub fn dostupna(self) -> bool {
        self == Cesta::Softver || self == Cesta::zistena()
    }

    /// Krátke meno do záznamov: `soft`, `arm`, `x86`.
    pub fn meno(self) -> &'static str {
        match self {
            Cesta::Softver => "soft",
            Cesta::Arm => "arm",
            Cesta::X86 => "x86",
        }
    }

    /// Ide o inštrukcie procesora (nie softvér)?
    pub fn hardver(self) -> bool {
        self != Cesta::Softver
    }
}

/// Kľúče kôl podľa cesty (hardvérové vznikajú len na procesore, ktorý inštrukcie má).
#[derive(Clone)]
enum Jadro {
    Soft(Box<rezy::Kluce>),
    #[cfg(target_arch = "aarch64")]
    Arm(Box<arm::Kluce>),
    #[cfg(target_arch = "x86_64")]
    X86(Box<x86::Kluce>),
}

/// Konštanty kôl Rcon[i] = xⁱ⁻¹ v GF(2⁸) (FIPS 197 5.2) – verejné, nezávisia od kľúča.
const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

/// Rozvrh kľúčov (FIPS 197 5.2, KeyExpansion): kľúče kôl 0 … nr ako bloky 16 B. SubWord v konštantnom čase
/// (obvod S-boxu v bitových rezoch).
fn rozvrh(kluc: &[u8]) -> Option<([[u8; 16]; 15], usize)> {
    let nk = match kluc.len() {
        16 => 4,
        32 => 8,
        _ => return None,
    };
    let nr = nk + 6;
    let mut w = [[0u8; 4]; 60];
    for (i, c) in kluc.chunks_exact(4).enumerate() {
        w[i] = [c[0], c[1], c[2], c[3]];
    }
    for i in nk..4 * (nr + 1) {
        let mut t = w[i - 1];
        if i % nk == 0 {
            // RotWord, SubWord, ⊕ Rcon
            let s = rezy::sub_word([t[1], t[2], t[3], t[0]]);
            t = [s[0] ^ RCON[i / nk - 1], s[1], s[2], s[3]];
        } else if nk > 6 && i % nk == 4 {
            t = rezy::sub_word(t);
        }
        let p = w[i - nk];
        w[i] = [p[0] ^ t[0], p[1] ^ t[1], p[2] ^ t[2], p[3] ^ t[3]];
    }
    let mut kola = [[0u8; 16]; 15];
    for (j, k) in kola.iter_mut().enumerate().take(nr + 1) {
        for c in 0..4 {
            k[4 * c..4 * c + 4].copy_from_slice(&w[4 * j + c]);
        }
    }
    w.iter_mut().for_each(|x| *x = [0; 4]);
    Some((kola, nr))
}

/// Bloková šifra AES s rozvrhnutým kľúčom (11 alebo 15 kľúčov kôl) a zvolenou [`Cesta`].
#[derive(Clone)]
pub struct Aes {
    nr: usize,
    jadro: Jadro,
}

impl std::fmt::Debug for Aes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Aes({} kôl, {}, kľúč skrytý)", self.nr, self.cesta().meno())
    }
}

/// Po najviac štyroch blokoch cez bitové rezy (posledná neúplná štvorica cez dočasné pole).
fn po_stvoriciach(bloky: &mut [[u8; 16]], f: impl Fn(&mut [[u8; 16]; 4])) {
    let mut kusy = bloky.chunks_exact_mut(4);
    for kus in &mut kusy {
        let mut s = [kus[0], kus[1], kus[2], kus[3]];
        f(&mut s);
        kus.copy_from_slice(&s);
    }
    let zvysok = kusy.into_remainder();
    if !zvysok.is_empty() {
        let mut s = [[0u8; 16]; 4];
        s[..zvysok.len()].copy_from_slice(zvysok);
        f(&mut s);
        zvysok.copy_from_slice(&s[..zvysok.len()]);
    }
}

impl Aes {
    /// Kľúč 16 B (AES-128) alebo 32 B (AES-256); iná dĺžka = `None`. Cesta [`Cesta::zistena`].
    pub fn novy(kluc: &[u8]) -> Option<Aes> {
        Aes::s_cestou(kluc, Cesta::zistena())
    }

    /// Ako [`Aes::novy`], ale so zvolenou cestou (skúšky, meranie); nedostupná cesta = `None`.
    pub fn s_cestou(kluc: &[u8], cesta: Cesta) -> Option<Aes> {
        let (mut kola, nr) = rozvrh(kluc)?;
        let jadro = match cesta {
            #[cfg(target_arch = "aarch64")]
            Cesta::Arm => arm::Kluce::nove(&kola, nr).map(|k| Jadro::Arm(Box::new(k))),
            #[cfg(target_arch = "x86_64")]
            Cesta::X86 => x86::Kluce::nove(&kola, nr).map(|k| Jadro::X86(Box::new(k))),
            Cesta::Softver => Some(Jadro::Soft(Box::new(rezy::Kluce::nove(&kola, nr)))),
            #[allow(unreachable_patterns)]
            _ => None,
        };
        kola.iter_mut().for_each(|k| *k = [0; 16]);
        Some(Aes { nr, jadro: jadro? })
    }

    /// Cesta výpočtu tohto kľúča.
    pub fn cesta(&self) -> Cesta {
        match self.jadro {
            Jadro::Soft(_) => Cesta::Softver,
            #[cfg(target_arch = "aarch64")]
            Jadro::Arm(_) => Cesta::Arm,
            #[cfg(target_arch = "x86_64")]
            Jadro::X86(_) => Cesta::X86,
        }
    }

    /// Zašifruje jeden blok (FIPS 197 5.1).
    pub fn blok(&self, b: &mut [u8; 16]) {
        self.zasifruj_bloky(std::slice::from_mut(b));
    }

    /// Dešifruje jeden blok (FIPS 197 5.3, InvCipher).
    pub fn desifruj_blok(&self, b: &mut [u8; 16]) {
        self.desifruj_bloky(std::slice::from_mut(b));
    }

    /// Zašifruje nezávislé bloky (ECB – stavebný kameň CTR) naraz.
    pub fn zasifruj_bloky(&self, bloky: &mut [[u8; 16]]) {
        match &self.jadro {
            Jadro::Soft(k) => po_stvoriciach(bloky, |s| rezy::zasifruj4(k, s)),
            #[cfg(target_arch = "aarch64")]
            Jadro::Arm(k) => k.zasifruj(bloky),
            #[cfg(target_arch = "x86_64")]
            Jadro::X86(k) => k.zasifruj(bloky),
        }
    }

    /// Dešifruje nezávislé bloky naraz (CBC ich potom zreťazí).
    pub fn desifruj_bloky(&self, bloky: &mut [[u8; 16]]) {
        match &self.jadro {
            Jadro::Soft(k) => po_stvoriciach(bloky, |s| rezy::desifruj4(k, s)),
            #[cfg(target_arch = "aarch64")]
            Jadro::Arm(k) => k.desifruj(bloky),
            #[cfg(target_arch = "x86_64")]
            Jadro::X86(k) => k.desifruj(bloky),
        }
    }
}

/// Dĺžka údajov CBC nie je násobkom 16 B alebo výplň PKCS #7 nesedí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaCbc {
    /// údaje nie sú celé bloky po 16 B
    Dlzka,
    /// posledný blok nemá platnú výplň PKCS #7 (RFC 5652 6.3) – zlý kľúč, IV alebo neúplné údaje
    Vypln,
}

impl std::fmt::Display for ChybaCbc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ChybaCbc::Dlzka => "AES-CBC: údaje nie sú celé bloky po 16 B",
            ChybaCbc::Vypln => "AES-CBC: neplatná výplň PKCS #7 (zlý kľúč, IV alebo neúplné údaje)",
        })
    }
}

impl std::error::Error for ChybaCbc {}

/// Blokov v jednej dávke CTR a CBC (256 B na zásobníku).
const DAVKA: usize = 16;

/// Dešifrovanie AES-CBC po kúskoch (NIST SP 800-38A 6.2) – napr. segment HLS `METHOD=AES-128` (RFC 8216 5.2),
/// ktorý prichádza zo siete postupne. Stav medzi kúskami je posledný blok šifry.
#[derive(Debug, Clone)]
pub struct DesifrovanieCbc {
    aes: Aes,
    predosly: [u8; 16],
}

impl DesifrovanieCbc {
    /// Kľúč 16 alebo 32 B a inicializačný vektor; iná dĺžka kľúča = `None`.
    pub fn nove(kluc: &[u8], iv: &[u8; 16]) -> Option<DesifrovanieCbc> {
        Some(DesifrovanieCbc { aes: Aes::novy(kluc)?, predosly: *iv })
    }

    /// Dešifruje na mieste celé bloky; dĺžka musí byť násobkom 16 B (inak sa nič nezmení). Bloky sa dešifrujú
    /// naraz po dávkach (Pᵢ = D(Cᵢ) ⊕ Cᵢ₋₁ – dešifrovanie blokov od seba nezávisí).
    pub fn desifruj(&mut self, data: &mut [u8]) -> Result<(), ChybaCbc> {
        if !data.len().is_multiple_of(16) {
            return Err(ChybaCbc::Dlzka);
        }
        for kus in data.chunks_mut(16 * DAVKA) {
            let n = kus.len() / 16;
            let mut sifra = [[0u8; 16]; DAVKA];
            for (s, c) in sifra.iter_mut().zip(kus.chunks_exact(16)) {
                s.copy_from_slice(c);
            }
            let mut d = sifra;
            self.aes.desifruj_bloky(&mut d[..n]);
            for (i, c) in kus.chunks_exact_mut(16).enumerate() {
                let p = if i == 0 { self.predosly } else { sifra[i - 1] };
                for ((x, y), z) in c.iter_mut().zip(d[i]).zip(p) {
                    *x = y ^ z;
                }
            }
            self.predosly = sifra[n - 1];
        }
        Ok(())
    }
}

/// Dĺžka otvoreného textu bez výplne PKCS #7 (RFC 5652 6.3): posledný bajt n ∈ 1..=16 a posledných n bajtov = n.
pub fn bez_vyplne_pkcs7(data: &[u8]) -> Result<usize, ChybaCbc> {
    let n = *data.last().ok_or(ChybaCbc::Vypln)? as usize;
    if n == 0 || n > 16 || n > data.len() || data[data.len() - n..].iter().any(|&x| x as usize != n) {
        return Err(ChybaCbc::Vypln);
    }
    Ok(data.len() - n)
}

/// Celé dešifrovanie AES-CBC s výplňou PKCS #7 – údaje sa skrátia na otvorený text.
pub fn cbc_desifruj(kluc: &[u8], iv: &[u8; 16], data: &mut Vec<u8>) -> Result<(), ChybaCbc> {
    if data.is_empty() {
        return Err(ChybaCbc::Dlzka);
    }
    let mut d = DesifrovanieCbc::nove(kluc, iv).ok_or(ChybaCbc::Dlzka)?;
    d.desifruj(data)?;
    let n = bez_vyplne_pkcs7(data)?;
    data.truncate(n);
    Ok(())
}

/// Násobenie hodnotou H pre GHASH podľa cesty kľúča.
#[derive(Clone)]
enum Ghash {
    Soft(Box<ghash::Soft>),
    #[cfg(target_arch = "aarch64")]
    Arm(arm::Ghash),
    #[cfg(target_arch = "x86_64")]
    X86(x86::Ghash),
}

impl Ghash {
    /// Y ← (Y ⊕ Bᵢ) · H pre bloky údajov (posledný doplnený nulami).
    fn pridaj(&self, y: &mut u128, data: &[u8]) {
        match self {
            Ghash::Soft(s) => s.pridaj(y, data),
            #[cfg(target_arch = "aarch64")]
            Ghash::Arm(g) => g.pridaj(y, data),
            #[cfg(target_arch = "x86_64")]
            Ghash::X86(g) => g.pridaj(y, data),
        }
    }
}

/// Autentizované šifrovanie AES-GCM s 12-bajtovým nonce a 16-bajtovou značkou (TLS 1.3 a 1.2).
#[derive(Clone)]
pub struct AesGcm {
    aes: Aes,
    ghash: Ghash,
}

impl std::fmt::Debug for AesGcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AesGcm({:?})", self.aes)
    }
}

/// Značka nesedí – údaje boli zmenené alebo zlý kľúč.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZlaZnacka;

impl AesGcm {
    /// Kľúč 16 alebo 32 B; cesta [`Cesta::zistena`].
    pub fn novy(kluc: &[u8]) -> Option<AesGcm> {
        AesGcm::s_cestou(kluc, Cesta::zistena())
    }

    /// Ako [`AesGcm::novy`], ale so zvolenou cestou (skúšky, meranie); nedostupná cesta = `None`.
    pub fn s_cestou(kluc: &[u8], cesta: Cesta) -> Option<AesGcm> {
        let aes = Aes::s_cestou(kluc, cesta)?;
        // H = E_K(0¹²⁸) (SP 800-38D 7.1)
        let mut h = [0u8; 16];
        aes.blok(&mut h);
        let h = u128::from_be_bytes(h);
        let ghash = match &aes.jadro {
            Jadro::Soft(_) => Ghash::Soft(Box::new(ghash::Soft::novy(h))),
            #[cfg(target_arch = "aarch64")]
            Jadro::Arm(k) => Ghash::Arm(k.ghash(h)),
            #[cfg(target_arch = "x86_64")]
            Jadro::X86(k) => Ghash::X86(k.ghash(h)),
        };
        Some(AesGcm { aes, ghash })
    }

    /// Cesta výpočtu (softvér alebo inštrukcie procesora).
    pub fn cesta(&self) -> Cesta {
        self.aes.cesta()
    }

    /// GHASH_H(A ‖ 0* ‖ C ‖ 0* ‖ [len(A)]₆₄ ‖ [len(C)]₆₄) (SP 800-38D 7.1, krok 5).
    fn ghash(&self, aad: &[u8], sifra: &[u8]) -> u128 {
        let mut y = 0u128;
        self.ghash.pridaj(&mut y, aad);
        self.ghash.pridaj(&mut y, sifra);
        let dlzky = ((aad.len() as u128 * 8) << 64) | (sifra.len() as u128 * 8);
        self.ghash.pridaj(&mut y, &dlzky.to_be_bytes());
        y
    }

    /// CTR so začiatkom J0 + 1 (J0 = nonce ‖ 0x00000001, SP 800-38D 7.1); `od` = prvé počítadlo; bloky počítadla
    /// sa šifrujú po dávkach (bitové rezy po štyroch, inštrukcie procesora prekryté).
    fn ctr(&self, nonce: &[u8; 12], od: u32, data: &mut [u8]) {
        let mut pocitadlo = od;
        for kus in data.chunks_mut(16 * DAVKA) {
            let n = kus.len().div_ceil(16);
            let mut bloky = [[0u8; 16]; DAVKA];
            for b in bloky.iter_mut().take(n) {
                b[..12].copy_from_slice(nonce);
                b[12..].copy_from_slice(&pocitadlo.to_be_bytes());
                // inc₃₂ (SP 800-38D 6.2)
                pocitadlo = pocitadlo.wrapping_add(1);
            }
            self.aes.zasifruj_bloky(&mut bloky[..n]);
            // po blokoch po 16 B (kompilátor ich spracuje celé naraz)
            for (c, k) in kus.chunks_mut(16).zip(&bloky) {
                for (x, y) in c.iter_mut().zip(k) {
                    *x ^= y;
                }
            }
        }
    }

    fn znacka(&self, nonce: &[u8; 12], aad: &[u8], sifra: &[u8]) -> [u8; 16] {
        let mut j0 = [0u8; 16];
        j0[..12].copy_from_slice(nonce);
        j0[15] = 1;
        self.aes.blok(&mut j0);
        (u128::from_be_bytes(j0) ^ self.ghash(aad, sifra)).to_be_bytes()
    }

    /// Zašifruje `data` na mieste; vráti značku.
    pub fn zasifruj(&self, nonce: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] {
        self.ctr(nonce, 2, data);
        self.znacka(nonce, aad, data)
    }

    /// Overí značku (v konštantnom čase) a až potom dešifruje na mieste.
    pub fn desifruj(
        &self,
        nonce: &[u8; 12],
        aad: &[u8],
        data: &mut [u8],
        znacka: &[u8],
    ) -> Result<(), ZlaZnacka> {
        if !rovnake(&self.znacka(nonce, aad, data), znacka) {
            return Err(ZlaZnacka);
        }
        self.ctr(nonce, 2, data);
        Ok(())
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::sha2::z_hex;

    /// Cesty, ktoré tento procesor vie (softvér vždy; na x86-64 a aarch64 s inštrukciami aj hardvér).
    fn cesty() -> Vec<Cesta> {
        Cesta::VSETKY.into_iter().filter(|c| c.dostupna()).collect()
    }

    /// xorshift64* – len skúšobné hodnoty
    fn nahodne(s: &mut u64) -> u64 {
        *s ^= *s >> 12;
        *s ^= *s << 25;
        *s ^= *s >> 27;
        s.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn nahodne_bajty(s: &mut u64, n: usize) -> Vec<u8> {
        (0..n).map(|_| nahodne(s) as u8).collect()
    }

    #[test]
    fn zistena_cesta() {
        let c = Cesta::zistena();
        assert!(c.dostupna() && Cesta::Softver.dostupna());
        assert_eq!(Cesta::VSETKY.iter().filter(|c| c.dostupna()).count(), if c.hardver() { 2 } else { 1 });
        #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
        assert_eq!(c, Cesta::Softver, "32-bitové ciele a WASM – softvér");
        let a = Aes::novy(&[0; 16]).unwrap();
        assert_eq!(a.cesta(), c);
        assert!(format!("{a:?}").contains("kľúč skrytý"));
        assert!(!format!("{:?}", AesGcm::novy(&[7; 16]).unwrap()).contains('7'), "Debug bez kľúča a H");
        println!("cesta AES na tomto procesore: {}", c.meno());
        assert_vyzadovana_cesta(c, std::env::var("ORCHIDEA_VYZADUJ_AES").ok().as_deref());
    }

    /// **H135 (nález H134 d3):** CI vyžaduje cestu premennou `ORCHIDEA_VYZADUJ_AES` (`arm`, `x86`, `soft`; prázdna
    /// alebo chýbajúca = bez požiadavky) – stroj bez PMULL by inak prešiel skúškami len softvérom bez varovania
    /// a cesta PMULL (02 X96, Cortex-A55) by v CI nebola povinne skúšaná.
    fn assert_vyzadovana_cesta(c: Cesta, vyzaduj: Option<&str>) {
        assert!(
            cesta_vyhovuje(c, vyzaduj),
            "CI vyžaduje cestu AES/GHASH „{}“, procesor ide cestou „{}“ (HWCAP_AES a HWCAP_PMULL?)",
            vyzaduj.unwrap_or("").trim(),
            c.meno()
        );
    }

    /// Bez paniky – WebAssembly (wasm32-wasip1) má panic=abort, `catch_unwind` tam paniku nezachytí.
    fn cesta_vyhovuje(c: Cesta, vyzaduj: Option<&str>) -> bool {
        vyzaduj.map(str::trim).filter(|v| !v.is_empty()).is_none_or(|v| v.eq_ignore_ascii_case(c.meno()))
    }

    /// H135 (nález H134 d3): požiadavka na cestu – zhoda bez ohľadu na veľkosť písmen, iná cesta zlyhá.
    #[test]
    fn vyzadovana_cesta_aes() {
        assert_vyzadovana_cesta(Cesta::Arm, Some("arm"));
        assert_vyzadovana_cesta(Cesta::Arm, Some("Arm"));
        assert_vyzadovana_cesta(Cesta::X86, Some(" x86 "));
        assert_vyzadovana_cesta(Cesta::Softver, None);
        assert_vyzadovana_cesta(Cesta::Softver, Some(""));
        assert!(
            !cesta_vyhovuje(Cesta::Softver, Some("arm")),
            "softvér namiesto požadovanej cesty ARM musí zlyhať"
        );
        assert!(!cesta_vyhovuje(Cesta::X86, Some("arm")));
    }

    #[test]
    fn rozvrh_kluca_ako_referencia() {
        let mut s = 11u64;
        for n in [16, 32] {
            for _ in 0..50 {
                let k = nahodne_bajty(&mut s, n);
                let (kola, nr) = rozvrh(&k).unwrap();
                let r = referencia::kola(&k);
                assert_eq!(nr + 1, r.len());
                assert_eq!(&kola[..=nr], &r[..]);
            }
        }
        assert!(rozvrh(&[0; 24]).is_none() && rozvrh(&[]).is_none());
    }

    #[test]
    fn substitucny_box_podla_fips197() {
        // FIPS 197 obr. 7: S(0x00) = 0x63, S(0x53) = 0xed, S(0xff) = 0x16, S(0x01) = 0x7c
        assert_eq!(rezy::sub_word([0x00, 0x53, 0xff, 0x01]), [0x63, 0xed, 0x16, 0x7c]);
        assert_eq!(
            [referencia::sbox(0x00), referencia::sbox(0x53), referencia::sbox(0xff), referencia::sbox(0x01)],
            [0x63, 0xed, 0x16, 0x7c]
        );
        let mut videne = [false; 256];
        for x in 0..=255u8 {
            videne[rezy::sub_word([x; 4])[0] as usize] = true;
            assert_eq!(referencia::inv_sbox(referencia::sbox(x)), x);
        }
        assert!(videne.iter().all(|&v| v), "permutácia");
    }

    #[test]
    fn fips197_priloha_c_vsetky_cesty() {
        for c in cesty() {
            let pt: [u8; 16] = z_hex("00112233445566778899aabbccddeeff").try_into().unwrap();
            for (k, ct) in [
                ("000102030405060708090a0b0c0d0e0f", "69c4e0d86a7b0430d8cdb78070b4c55a"),
                (
                    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                    "8ea2b7ca516745bfeafc49904b496089",
                ),
            ] {
                let aes = Aes::s_cestou(&z_hex(k), c).unwrap();
                let mut b = pt;
                aes.blok(&mut b);
                assert_eq!(b.to_vec(), z_hex(ct), "C.1/C.3 {c:?}");
                aes.desifruj_blok(&mut b);
                assert_eq!(b, pt, "InvCipher {c:?}");
            }
            // príloha B: kľúč 2b7e…, vstup 3243f6a8…
            let mut b: [u8; 16] = z_hex("3243f6a8885a308d313198a2e0370734").try_into().unwrap();
            Aes::s_cestou(&z_hex("2b7e151628aed2a6abf7158809cf4f3c"), c).unwrap().blok(&mut b);
            assert_eq!(b.to_vec(), z_hex("3925841d02dc09fbdc118597196a0b32"), "{c:?}");
            assert!(Aes::s_cestou(&[0; 24], c).is_none(), "AES-192 TLS 1.3 nepotrebuje");
        }
    }

    #[test]
    fn nahodne_bloky_vsetky_cesty_ako_referencia() {
        let mut s = 0x5eed_u64;
        for n in [16usize, 32] {
            for pokus in 0..40 {
                let k = nahodne_bajty(&mut s, n);
                let kola = referencia::kola(&k);
                // 1 až 23 blokov – neúplné štvorice aj dávky
                let pocet = 1 + pokus % 23;
                let bloky: Vec<[u8; 16]> =
                    (0..pocet).map(|_| nahodne_bajty(&mut s, 16).try_into().unwrap()).collect();
                let mut cakane = bloky.clone();
                cakane.iter_mut().for_each(|b| referencia::blok(&kola, b));
                let mut cakane_d = bloky.clone();
                cakane_d.iter_mut().for_each(|b| referencia::desifruj_blok(&kola, b));
                for c in cesty() {
                    let aes = Aes::s_cestou(&k, c).unwrap();
                    let mut v = bloky.clone();
                    aes.zasifruj_bloky(&mut v);
                    assert_eq!(v, cakane, "šifrovanie {c:?} AES-{} {pocet} blokov", n * 8);
                    let mut d = bloky.clone();
                    aes.desifruj_bloky(&mut d);
                    assert_eq!(d, cakane_d, "dešifrovanie {c:?}");
                    let mut b = bloky[0];
                    aes.blok(&mut b);
                    assert_eq!(b, cakane[0]);
                }
            }
        }
    }

    #[test]
    fn hardverove_nasobenie_bez_prenosu() {
        let mut s = 99u64;
        for _ in 0..1000 {
            let (a, b) = (nahodne(&mut s), nahodne(&mut s));
            let soft = ghash::nasob64_soft(a, b);
            #[cfg(target_arch = "x86_64")]
            if let Some(hw) = x86::nasob64_hw(a, b) {
                assert_eq!(hw, soft, "PCLMULQDQ {a:#x} · {b:#x}");
            }
            #[cfg(target_arch = "aarch64")]
            if let Some(hw) = arm::nasob64_hw(a, b) {
                assert_eq!(hw, soft, "PMULL {a:#x} · {b:#x}");
            }
            let _ = soft;
        }
    }

    #[test]
    fn cbc_podla_sp800_38a_a_pkcs7() {
        let k = z_hex("2b7e151628aed2a6abf7158809cf4f3c");
        let iv: [u8; 16] = z_hex("000102030405060708090a0b0c0d0e0f").try_into().unwrap();
        // SP 800-38A F.2.2 (CBC-AES128.Decrypt), zopakované aj `openssl enc -aes-128-cbc -nopad`
        let sifra = z_hex(
            "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2\
             73bed6b8e3c1743b7116e69e222295163ff1caa1681fac09120eca307586e1a7",
        );
        let otvoreny = z_hex(
            "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51\
             30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710",
        );
        let mut naraz = sifra.clone();
        DesifrovanieCbc::nove(&k, &iv).unwrap().desifruj(&mut naraz).unwrap();
        assert_eq!(naraz, otvoreny);
        // po kúskoch (16, 32, 16 B) – rovnaký výsledok
        let mut d = DesifrovanieCbc::nove(&k, &iv).unwrap();
        let mut kusy = sifra.clone();
        let (a, zvysok) = kusy.split_at_mut(16);
        let (b, c) = zvysok.split_at_mut(32);
        for kus in [a, b, c] {
            d.desifruj(kus).unwrap();
        }
        assert_eq!(kusy, otvoreny);
        // výplň PKCS #7 – šifry z `openssl enc -aes-128-cbc` (s výplňou)
        let mut v = z_hex("2bb950c85db8524bb48472eb5b2eb577ae4c2a51ceeae4940e203257213f8fca");
        cbc_desifruj(&k, &iv, &mut v).unwrap();
        assert_eq!(v, b"HLS segment ORCHIDEA");
        let mut v = z_hex("64768548007aef9f3d258e5c34cdc21bde0a1268436e159434fc21de3696d928");
        cbc_desifruj(&k, &iv, &mut v).unwrap();
        assert_eq!(v, b"0123456789abcdef", "celý blok výplne 0x10");
        // chyby
        let mut v = z_hex("2bb950c85db8524bb48472eb5b2eb577ae4c2a51ceeae4940e203257213f8fca");
        v[31] ^= 1;
        assert_eq!(cbc_desifruj(&k, &iv, &mut v), Err(ChybaCbc::Vypln), "zmenený posledný blok");
        assert_eq!(cbc_desifruj(&k, &iv, &mut vec![0u8; 15]), Err(ChybaCbc::Dlzka));
        assert_eq!(cbc_desifruj(&k, &iv, &mut Vec::new()), Err(ChybaCbc::Dlzka));
        assert_eq!(DesifrovanieCbc::nove(&k, &iv).unwrap().desifruj(&mut [0u8; 17]), Err(ChybaCbc::Dlzka));
        assert_eq!(bez_vyplne_pkcs7(&[1, 2, 3, 0]), Err(ChybaCbc::Vypln));
        assert_eq!(bez_vyplne_pkcs7(&[17; 17]), Err(ChybaCbc::Vypln));
        assert_eq!(bez_vyplne_pkcs7(&[9, 3, 2, 3]), Err(ChybaCbc::Vypln));
        assert_eq!(bez_vyplne_pkcs7(&[9, 3, 3, 3]), Ok(1));
    }

    #[test]
    fn cbc_dlhe_po_kuskoch_vsetky_cesty() {
        // 1000 blokov (viac dávok) zašifrovaných referenciou, dešifrovanie každou cestou naraz aj po nerovných kúskoch
        let mut s = 4242u64;
        let k = nahodne_bajty(&mut s, 16);
        let kola = referencia::kola(&k);
        let iv: [u8; 16] = nahodne_bajty(&mut s, 16).try_into().unwrap();
        let otvoreny = nahodne_bajty(&mut s, 16 * 1000);
        let mut sifra = otvoreny.clone();
        let mut p = iv;
        for kus in sifra.chunks_exact_mut(16) {
            let mut b: [u8; 16] = std::array::from_fn(|i| kus[i] ^ p[i]);
            referencia::blok(&kola, &mut b);
            kus.copy_from_slice(&b);
            p = b;
        }
        for c in cesty() {
            let aes = Aes::s_cestou(&k, c).unwrap();
            let mut d = DesifrovanieCbc { aes: aes.clone(), predosly: iv };
            let mut v = sifra.clone();
            let mut od = 0;
            for (i, n) in [1usize, 15, 16, 17, 300, 5, 646].iter().enumerate() {
                assert!(od + n <= 1000, "{i}");
                d.desifruj(&mut v[16 * od..16 * (od + n)]).unwrap();
                od += n;
            }
            assert_eq!(od, 1000);
            assert_eq!(v, otvoreny, "{c:?}");
        }
    }

    fn gcm(kluc: &str, iv: &str, pt: &str, aad: &str, ct: &str, tag: &str) {
        for c in cesty() {
            let g = AesGcm::s_cestou(&z_hex(kluc), c).unwrap();
            assert_eq!(g.cesta(), c);
            let nonce: [u8; 12] = z_hex(iv).try_into().unwrap();
            let mut d = z_hex(pt);
            let t = g.zasifruj(&nonce, &z_hex(aad), &mut d);
            assert_eq!(d, z_hex(ct), "šifrový text {c:?}");
            assert_eq!(t.to_vec(), z_hex(tag), "značka {c:?}");
            assert_eq!(g.desifruj(&nonce, &z_hex(aad), &mut d, &t), Ok(()));
            assert_eq!(d, z_hex(pt));
            let mut zmenene = z_hex(ct);
            if let Some(b) = zmenene.first_mut() {
                *b ^= 1;
                assert_eq!(g.desifruj(&nonce, &z_hex(aad), &mut zmenene, &t), Err(ZlaZnacka));
            }
            let mut zla = t;
            zla[15] ^= 0x80;
            let mut nezmenene = z_hex(ct);
            assert_eq!(g.desifruj(&nonce, &z_hex(aad), &mut nezmenene, &zla), Err(ZlaZnacka));
            assert_eq!(nezmenene, z_hex(ct), "pri zlej značke sa nič nedešifruje");
        }
    }

    #[test]
    fn gcm_vektory_specifikacie() {
        // Testovacie prípady 1–4 a 13–16 zo špecifikácie GCM (McGrew a Viega, príloha B; prevzaté NIST)
        gcm(
            "00000000000000000000000000000000",
            "000000000000000000000000",
            "",
            "",
            "",
            "58e2fccefa7e3061367f1d57a4e7455a",
        );
        gcm(
            "00000000000000000000000000000000",
            "000000000000000000000000",
            "00000000000000000000000000000000",
            "",
            "0388dace60b6a392f328c2b971b2fe78",
            "ab6e47d42cec13bdf53a67b21257bddf",
        );
        gcm(
            "feffe9928665731c6d6a8f9467308308",
            "cafebabefacedbaddecaf888",
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525\
             b16aedf5aa0de657ba637b391aafd255",
            "",
            "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa05\
             1ba30b396a0aac973d58e091473f5985",
            "4d5c2af327cd64a62cf35abd2ba6fab4",
        );
        gcm(
            "feffe9928665731c6d6a8f9467308308",
            "cafebabefacedbaddecaf888",
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525\
             b16aedf5aa0de657ba637b39",
            "feedfacedeadbeeffeedfacedeadbeefabaddad2",
            "42831ec2217774244b7221b784d0d49ce3aa212f2c02a4e035c17e2329aca12e21d514b25466931c7d8f6a5aac84aa05\
             1ba30b396a0aac973d58e091",
            "5bc94fbc3221a5db94fae95ae7121a47",
        );
        let k256 = "0000000000000000000000000000000000000000000000000000000000000000";
        gcm(k256, "000000000000000000000000", "", "", "", "530f8afbc74536b9a963b4f1c4cb738b");
        gcm(
            k256,
            "000000000000000000000000",
            "00000000000000000000000000000000",
            "",
            "cea7403d4d606b6e074ec5d3baf39d18",
            "d0d1c8a799996bf0265b98b5d48ab919",
        );
        let k = "feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308";
        gcm(
            k,
            "cafebabefacedbaddecaf888",
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525\
             b16aedf5aa0de657ba637b391aafd255",
            "",
            "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838\
             c5f61e6393ba7a0abcc9f662898015ad",
            "b094dac5d93471bdec1a502270e3cc6c",
        );
        gcm(
            k,
            "cafebabefacedbaddecaf888",
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a721c3c0c95956809532fcf0e2449a6b525\
             b16aedf5aa0de657ba637b39",
            "feedfacedeadbeeffeedfacedeadbeefabaddad2",
            "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa8cb08e48590dbb3da7b08b1056828838\
             c5f61e6393ba7a0abcc9f662",
            "76fc6ece0f4e1768cddf8853bb2d551b",
        );
    }

    #[test]
    fn gcm_nahodne_vsetky_cesty_ako_referencia() {
        // dĺžky okolo hraníc bloku, štvorice a dávky; záznam TLS 16 KB + typ
        let mut s = 0xa5a5_1234u64;
        let dlzky = [0usize, 1, 15, 16, 17, 31, 63, 64, 65, 255, 256, 257, 1000, 4096, 16385];
        for (i, &n) in dlzky.iter().enumerate() {
            let k = nahodne_bajty(&mut s, if i % 2 == 0 { 16 } else { 32 });
            let nonce: [u8; 12] = nahodne_bajty(&mut s, 12).try_into().unwrap();
            let aad = nahodne_bajty(&mut s, i * 3 % 37);
            let pt = nahodne_bajty(&mut s, n);
            let (ct, tag) = referencia::gcm(&k, &nonce, &aad, &pt);
            for c in cesty() {
                let g = AesGcm::s_cestou(&k, c).unwrap();
                let mut d = pt.clone();
                assert_eq!(g.zasifruj(&nonce, &aad, &mut d), tag, "značka {c:?} n={n}");
                assert_eq!(d, ct, "šifra {c:?} n={n}");
                assert_eq!(g.desifruj(&nonce, &aad, &mut d, &tag), Ok(()));
                assert_eq!(d, pt);
            }
        }
    }

    /// H128: GHASH hardvérom po štyroch blokoch s jednou redukciou = softvér po blokoch – všetky dĺžky AAD
    /// a údajov okolo hraníc štvoríc (aj zvyšky 1–3 bloky a neúplný blok), mnoho kľúčov H.
    #[test]
    fn ghash_po_stvoriciach_ako_po_blokoch() {
        let mut s = 0x0123_4567_89ab_cdefu64;
        for pokus in 0..60 {
            let k = nahodne_bajty(&mut s, if pokus % 2 == 0 { 16 } else { 32 });
            let soft = AesGcm::s_cestou(&k, Cesta::Softver).unwrap();
            let aad = nahodne_bajty(&mut s, pokus % 41);
            for n in (0..=200).chain([255, 256, 257, 1024, 16384]) {
                let data = nahodne_bajty(&mut s, n);
                let cakane = soft.ghash(&aad, &data);
                for c in cesty() {
                    assert_eq!(AesGcm::s_cestou(&k, c).unwrap().ghash(&aad, &data), cakane, "{c:?} n={n}");
                }
            }
        }
    }

    #[test]
    fn gcm_pocitadlo_pretecie_mod_2_32() {
        // inc₃₂ (SP 800-38D 6.2): počítadlo od 0xffff_fffe – priamo cez CTR proti referencii
        let mut s = 7u64;
        let k = nahodne_bajty(&mut s, 16);
        let kola = referencia::kola(&k);
        let nonce = [9u8; 12];
        for c in cesty() {
            let g = AesGcm::s_cestou(&k, c).unwrap();
            let mut d = vec![0u8; 16 * 5];
            g.ctr(&nonce, 0xffff_fffe, &mut d);
            for (i, kus) in d.chunks_exact(16).enumerate() {
                let mut b = [0u8; 16];
                b[..12].copy_from_slice(&nonce);
                b[12..].copy_from_slice(&0xffff_fffeu32.wrapping_add(i as u32).to_be_bytes());
                referencia::blok(&kola, &mut b);
                assert_eq!(kus, b, "{c:?} blok {i}");
            }
        }
    }

    /// H56: mikromeranie ciest (ručne): `cargo test --release -p orchidea-kryptografia meranie_aes -- --ignored
    /// --nocapture`. Pôvodná implementácia (`referencia`) pre porovnanie len na 16 KB (je veľmi pomalá).
    #[test]
    #[ignore]
    fn meranie_aes() {
        use std::time::Instant;
        let cas_us = |f: &mut dyn FnMut()| {
            let t = Instant::now();
            let mut n = 0u32;
            while n == 0 || t.elapsed().as_secs_f64() < 0.3 {
                f();
                n += 1;
            }
            t.elapsed().as_secs_f64() * 1e6 / n as f64
        };
        let nonce = [7u8; 12];
        let aad = [0x17u8, 3, 3, 0x40, 0x11];
        for n in [16usize << 10, 1 << 20] {
            for dlzka_kluca in [16usize, 32] {
                let k = vec![1u8; dlzka_kluca];
                for c in Cesta::VSETKY.into_iter().filter(|c| c.dostupna()) {
                    let g = AesGcm::s_cestou(&k, c).unwrap();
                    let mut d = vec![0x5au8; n];
                    let zas = cas_us(&mut || {
                        g.zasifruj(&nonce, &aad, &mut d);
                    });
                    let mut sifra = vec![0x5au8; n];
                    let t = g.zasifruj(&nonce, &aad, &mut sifra);
                    let des = cas_us(&mut || {
                        let mut x = sifra.clone();
                        assert!(g.desifruj(&nonce, &aad, &mut x, &t).is_ok());
                    });
                    // zložky: samotné AES (bloky počítadla) a samotný GHASH
                    let mut bloky = vec![[0u8; 16]; n / 16];
                    let aes_us = cas_us(&mut || g.aes.zasifruj_bloky(&mut bloky));
                    let gh_us = cas_us(&mut || {
                        let mut y = 0u128;
                        g.ghash.pridaj(&mut y, &d);
                        std::hint::black_box(y);
                    });
                    println!(
                        "  zložky {:<4} AES {:>9.1} µs ({:>6.1} MB/s), GHASH {:>9.1} µs ({:>6.1} MB/s)",
                        c.meno(),
                        aes_us,
                        n as f64 / aes_us,
                        gh_us,
                        n as f64 / gh_us
                    );
                    let mut cbc = DesifrovanieCbc { aes: Aes::s_cestou(&k, c).unwrap(), predosly: [0; 16] };
                    let cbc_us = cas_us(&mut || {
                        cbc.desifruj(&mut d).unwrap();
                    });
                    println!(
                        "AES-{}-GCM {:<4} {:>5} KB  zašifruj {:>9.1} µs ({:>6.1} MB/s)  dešifruj {:>9.1} µs ({:>6.1} MB/s)  | CBC dešifruj {:>9.1} µs ({:>6.1} MB/s)",
                        dlzka_kluca * 8,
                        c.meno(),
                        n >> 10,
                        zas,
                        n as f64 / zas,
                        des,
                        n as f64 / des,
                        cbc_us,
                        n as f64 / cbc_us
                    );
                }
                if n <= 16 << 10 {
                    let pt = vec![0x5au8; n];
                    let us = cas_us(&mut || {
                        referencia::gcm(&k, &nonce, &aad, &pt);
                    });
                    println!(
                        "AES-{}-GCM pôvodná {:>5} KB  zašifruj {:>9.1} µs ({:>6.1} MB/s)",
                        dlzka_kluca * 8,
                        n >> 10,
                        us,
                        n as f64 / us
                    );
                }
            }
        }
    }
}
