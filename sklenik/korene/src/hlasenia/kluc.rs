//! **H499 – kľúč hlásení jednej krabičky** (`K`, 32 náhodných bajtov) a jej pseudonym.
//!
//! Kľúč poznajú len krabička (2. oddiel, `ORCHIDEA/HLASENIA/KLUC.TXT`) a počítač vlastníka (chránený súbor,
//! [`super::kluce_pc`]). Vznikne v Zapisovači pri zápise karty alebo na krabičke, keď človek zapne hlásenia a kľúč
//! ešte nie je. Súbor má kontrolný súčet – **poškodený súbor je chyba**, nikdy sa ticho nenahradí novým kľúčom.
//!
//! Tajné bajty: `Debug` ich nevypíše, porovnanie je v konštantnom čase, prevod na šestnástkové číslice a späť
//! nevetví ani neindexuje podľa hodnoty a pri zahodení sa prepíšu nulami.

use super::oh2::{self, Chyba, ChybaZostavenia, Sprava, vymaz};
use super::rele::KlucVolania;
use super::{hex, je_pseudonym};
use orchidea_kryptografia::rovnake;
use orchidea_kryptografia::{Odtlacok, sha2::Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// Meno súboru s kľúčom v priečinku `ORCHIDEA/HLASENIA` na 2. oddiele karty.
pub const SUBOR_KLUCA: &str = "KLUC.TXT";
/// Priečinok hlásení na 2. oddiele karty.
pub const PRIECINOK_NA_KARTE: &str = "ORCHIDEA/HLASENIA";
/// Cesta súboru s kľúčom na 2. oddiele karty (s `/`).
pub const CESTA_NA_KARTE: &str = "ORCHIDEA/HLASENIA/KLUC.TXT";
/// Verzia súboru.
const VERZIA: &str = "1";
/// Najväčší súbor kľúča (dlhší nie je náš).
const NAJVIAC_SUBOR_B: usize = 1024;
/// Náhodných bajtov na nový kľúč: 8 na pseudonym a 32 na `K`.
pub const NAHODA_B: usize = 40;
/// **Verejný skúšobný kľúč** zo vzorov `tests/vzory/oh2.json` – [`KlucKrabicky`] ho nikdy neprijme.
const VEREJNY_SKUSOBNY: [u8; 32] = {
    let mut k = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        k[i] = i as u8;
        i += 1;
    }
    k
};

/// Prečo sa kľúč nedá použiť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaKluca {
    /// súbor má inú verziu, ako tento program pozná
    Verzia,
    /// súbor je poškodený alebo neúplný
    Poskodeny,
    /// verejný skúšobný kľúč alebo hodnota, ktorá nie je náhodná
    Skusobny,
}

impl std::fmt::Display for ChybaKluca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ChybaKluca::Verzia => "súbor s kľúčom hlásení má neznámu verziu",
            ChybaKluca::Poskodeny => "súbor s kľúčom hlásení je poškodený",
            ChybaKluca::Skusobny => "kľúč hlásení je len skúšobný",
        })
    }
}

/// Kľúč hlásení jednej krabičky.
#[derive(Clone)]
pub struct KlucKrabicky {
    pseudonym: String,
    k: [u8; 32],
}

impl std::fmt::Debug for KlucKrabicky {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KlucKrabicky({}, tajné)", self.pseudonym)
    }
}

impl Drop for KlucKrabicky {
    fn drop(&mut self) {
        vymaz(&mut self.k);
    }
}

impl KlucKrabicky {
    fn z_casti(pseudonym: String, k: [u8; 32]) -> Result<KlucKrabicky, ChybaKluca> {
        // zostavené hneď, aby sa `k` vymazalo aj pri chybe
        let kluc = KlucKrabicky { pseudonym, k };
        if !je_pseudonym(&kluc.pseudonym) {
            return Err(ChybaKluca::Poskodeny);
        }
        let same_rovnake = rovnake(&kluc.k, &[kluc.k[0]; 32]);
        if rovnake(&kluc.k, &VEREJNY_SKUSOBNY) | same_rovnake {
            return Err(ChybaKluca::Skusobny);
        }
        Ok(kluc)
    }

    /// Nový kľúč a nový pseudonym z náhodných bajtov (jadro `/dev/urandom` alebo systémový generátor Windows).
    pub fn novy(nahoda: &[u8; NAHODA_B]) -> Result<KlucKrabicky, ChybaKluca> {
        let (p, k) = nahoda.split_at(8);
        let mut kk = [0u8; 32];
        kk.copy_from_slice(k);
        let v = KlucKrabicky::z_casti(hex(p), kk);
        vymaz(&mut kk);
        v
    }

    /// Pseudonym krabičky (navonok, 16 malých šestnástkových číslic).
    pub fn pseudonym(&self) -> &str {
        &self.pseudonym
    }

    /// Ten istý kľúč aj pseudonym? (konštantný čas)
    pub fn rovnaky(&self, iny: &KlucKrabicky) -> bool {
        rovnake(&self.k, &iny.k) & (self.pseudonym == iny.pseudonym)
    }

    /// Riadok OH2 pre relé – [`oh2::zasifruj`].
    pub fn zasifruj(
        &self,
        s: &[u8; oh2::S_B],
        pocitadlo: u64,
        text: &str,
    ) -> Result<String, ChybaZostavenia> {
        oh2::zasifruj(&self.k, &self.pseudonym, s, pocitadlo, text)
    }

    /// Otvorí riadok OH2 tejto krabičky – [`oh2::desifruj`].
    pub fn desifruj(&self, riadok: &str) -> Result<Sprava, Chyba> {
        oh2::desifruj(&self.k, riadok)
    }

    /// Kľúč krabičky pre relé – [`oh2::kluc_rele`].
    pub fn kluc_rele(&self) -> [u8; 32] {
        oh2::kluc_rele(&self.k)
    }

    /// Kľúč zo súboru na karte; `Ok(None)` = súbor nie je. Poškodený alebo nečitateľný súbor je chyba (text bez obsahu
    /// súboru).
    pub fn zo_suboru(cesta: &Path) -> Result<Option<KlucKrabicky>, String> {
        let chyba = |e: io::Error| format!("súbor s kľúčom hlásení sa nedá čítať: {e}");
        let f = match File::open(cesta) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(chyba(e)),
        };
        let mut t = Vec::with_capacity(NAJVIAC_SUBOR_B + 1);
        let r = f.take(NAJVIAC_SUBOR_B as u64 + 1).read_to_end(&mut t);
        let k = KlucKrabicky::z_textu(&t);
        vymaz(&mut t);
        r.map_err(chyba)?;
        k.map(Some).map_err(|e| e.to_string())
    }

    /// Hodnota `Authorization` pre relé (kľúč krabičky pre relé) – **len na relé, nikdy inam**.
    pub fn volanie_rele(&self) -> KlucVolania {
        let mut k = self.kluc_rele();
        let mut znaky = tajne_do_base64url(&k);
        vymaz(&mut k);
        let v = KlucVolania::zo_znakov(&znaky);
        vymaz(&mut znaky);
        v
    }

    /// Odtlačok kľúča krabičky pre relé (SHA-256, šestnástkovo) – netajný, relé ním krabičku spozná.
    pub fn odtlacok_rele(&self) -> String {
        let mut k = self.kluc_rele();
        let o = hex(&Sha256::z(&k));
        vymaz(&mut k);
        o
    }

    /// Text súboru s kľúčom (**tajný** – po zápise ho treba vymazať, [`vymaz_text`]).
    pub fn do_textu(&self) -> Vec<u8> {
        let mut jadro = jadro_suboru(&self.pseudonym, &self.k);
        let sucet = sucet(&jadro);
        let mut t = Vec::with_capacity(NAJVIAC_SUBOR_B);
        t.extend_from_slice(
            "# ORCHIDEA – kľúč hlásení tejto krabičky (H499). Tajný: nikomu ho neposielaj.\n".as_bytes(),
        );
        t.extend_from_slice(&jadro);
        t.extend_from_slice(b"sucet=");
        t.extend_from_slice(sucet.as_bytes());
        t.push(b'\n');
        vymaz(&mut jadro);
        t
    }

    /// Kľúč zo súboru ([`KlucKrabicky::do_textu`]). Riadky `#` a prázdne sa preskočia; čokoľvek iné navyše, chýbajúce
    /// alebo zmenené = [`ChybaKluca::Poskodeny`].
    pub fn z_textu(t: &[u8]) -> Result<KlucKrabicky, ChybaKluca> {
        if t.len() > NAJVIAC_SUBOR_B {
            return Err(ChybaKluca::Poskodeny);
        }
        let mut riadky = t
            .split(|&b| b == b'\n')
            .map(|r| r.strip_suffix(b"\r").unwrap_or(r))
            .filter(|r| !r.is_empty() && !r.starts_with(b"#"));
        let mut pole = |k: &[u8]| riadky.next().and_then(|r| r.strip_prefix(k)).ok_or(ChybaKluca::Poskodeny);
        let verzia = pole(b"verzia=")?;
        if verzia != VERZIA.as_bytes() {
            let cislo = !verzia.is_empty() && verzia.iter().all(u8::is_ascii_digit);
            return Err(if cislo { ChybaKluca::Verzia } else { ChybaKluca::Poskodeny });
        }
        let pseudonym = pole(b"pseudonym=")?;
        let kluc = pole(b"kluc=")?;
        let sucet_suboru = pole(b"sucet=")?;
        if riadky.next().is_some() {
            return Err(ChybaKluca::Poskodeny);
        }
        let pseudonym =
            std::str::from_utf8(pseudonym).ok().filter(|p| je_pseudonym(p)).ok_or(ChybaKluca::Poskodeny)?;
        let mut k = tajne_z_hex(kluc).ok_or(ChybaKluca::Poskodeny)?;
        let mut jadro = jadro_suboru(pseudonym, &k);
        let sedi = rovnake(sucet(&jadro).as_bytes(), sucet_suboru);
        vymaz(&mut jadro);
        let v =
            if sedi { KlucKrabicky::z_casti(pseudonym.to_string(), k) } else { Err(ChybaKluca::Poskodeny) };
        vymaz(&mut k);
        v
    }
}

/// Vymaže z pamäte text súboru s kľúčom.
pub fn vymaz_text(t: &mut [u8]) {
    vymaz(t);
}

/// Riadky súboru, ktoré kryje kontrolný súčet.
fn jadro_suboru(pseudonym: &str, k: &[u8; 32]) -> Vec<u8> {
    let mut t = Vec::with_capacity(160);
    t.extend_from_slice(format!("verzia={VERZIA}\npseudonym={pseudonym}\nkluc=").as_bytes());
    let mut h = tajne_do_hex(k);
    t.extend_from_slice(&h);
    vymaz(&mut h);
    t.push(b'\n');
    t
}

/// Kontrolný súčet súboru: prvých 8 bajtov SHA-256 (odhalí poškodenie karty, nie je to podpis).
fn sucet(jadro: &[u8]) -> String {
    hex(&Sha256::z(jadro)[..8])
}

/// Tajné bajty na malé šestnástkové číslice bez vetvenia a tabuľky: `'0' + n`, od 10 navyše `'a' − '0' − 10`.
fn tajne_do_hex(k: &[u8; 32]) -> [u8; 64] {
    let cifra = |n: u8| {
        let n = i32::from(n);
        (48 + n + (((9 - n) >> 31) & 39)) as u8
    };
    let mut h = [0u8; 64];
    for (d, b) in h.chunks_exact_mut(2).zip(k) {
        d[0] = cifra(b >> 4);
        d[1] = cifra(b & 15);
    }
    h
}

/// Tajných 32 bajtov na base64url bez doplnenia (43 znakov), bez vetvenia a tabuľky podľa hodnoty.
fn tajne_do_base64url(k: &[u8; 32]) -> [u8; 43] {
    // rozsahy abecedy A–Z, a–z, 0–9, „-“, „_“ – posuny sa pripočítajú maskou
    let znak = |v: i32| {
        let c = v
            + 65
            + (((25 - v) >> 31) & 6)
            + (((51 - v) >> 31) & -75)
            + (((61 - v) >> 31) & -13)
            + (((62 - v) >> 31) & 49);
        c as u8
    };
    let mut z = [0u8; 43];
    for (d, b) in z.chunks_mut(4).zip(k.chunks(3)) {
        let n = b.iter().enumerate().fold(0i32, |n, (i, x)| n | (i32::from(*x) << (16 - 8 * i)));
        for (i, c) in d.iter_mut().enumerate() {
            *c = znak((n >> (18 - 6 * i)) & 63);
        }
    }
    z
}

/// Späť z 64 malých šestnástkových číslic, bez vetvenia podľa hodnoty (platnosť sa zistí až na konci).
fn tajne_z_hex(h: &[u8]) -> Option<[u8; 32]> {
    // (hodnota, −1 = platná číslica)
    let cifra = |c: u8| {
        let c = i32::from(c);
        let cislica = ((47 - c) & (c - 58)) >> 31;
        let pismeno = ((96 - c) & (c - 103)) >> 31;
        ((cislica & (c - 48)) | (pismeno & (c - 87)), cislica | pismeno)
    };
    if h.len() != 64 {
        return None;
    }
    let mut k = [0u8; 32];
    let mut platne = -1i32;
    for (b, d) in k.iter_mut().zip(h.chunks_exact(2)) {
        let ((a, pa), (c, pc)) = (cifra(d[0]), cifra(d[1]));
        *b = ((a << 4) | c) as u8;
        platne &= pa & pc;
    }
    (platne == -1).then_some(k)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn kluc(i: u8) -> KlucKrabicky {
        let n: [u8; NAHODA_B] = std::array::from_fn(|j| (j as u8).wrapping_mul(29).wrapping_add(i) ^ 0x5a);
        KlucKrabicky::novy(&n).unwrap()
    }

    /// **H499:** šestnástkový zápis tajných bajtov bez tabuľky = bežný zápis; veľké písmená, iné znaky a dĺžka nie.
    #[test]
    fn h499_tajne_hex() {
        for z in 0..=7u8 {
            let k: [u8; 32] = std::array::from_fn(|i| z * 32 + i as u8);
            let h = tajne_do_hex(&k);
            assert_eq!(h.to_vec(), hex(&k).into_bytes());
            assert_eq!(tajne_z_hex(&h), Some(k));
        }
        for c in 0..=255u8 {
            let mut h = [b'0'; 64];
            h[63] = c;
            let platny = c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
            assert_eq!(tajne_z_hex(&h).is_some(), platny, "{c}");
        }
        assert_eq!(tajne_z_hex(&[b'0'; 63]), None);
        assert_eq!(tajne_z_hex(&[b'0'; 66]), None);
    }

    /// **H501:** base64url tajných bajtov bez tabuľky = bežný zápis; `Authorization` a odtlačok pre relé sedia so vzorom
    /// dohodnutým s relé (verejný skúšobný kľúč).
    #[test]
    fn h501_volanie_rele() {
        for z in 0..=255u8 {
            let k: [u8; 32] =
                std::array::from_fn(|i| z.wrapping_mul(7).wrapping_add((i as u8).wrapping_mul(z | 1)));
            assert_eq!(
                tajne_do_base64url(&k).to_vec(),
                orchidea_pomocky::base64::zakoduj_url(&k).into_bytes()
            );
        }
        let vzor = KlucKrabicky { pseudonym: "0123456789abcdef".into(), k: VEREJNY_SKUSOBNY };
        assert_eq!(vzor.volanie_rele().autorizacia(), "Bearer -34z_SMIqTPgV-mvxe5kLgqALXmXU68Mrpdl0xfjwAo");
        assert_eq!(vzor.odtlacok_rele(), "697a4e67ab616b800581c5a463b6e1d98042b63ccfcc74f2047f756fe68c0a54");
    }

    /// **H499:** súbor kľúča tam a späť; každý zmenený, chýbajúci alebo pridaný bajt = chyba (nikdy iný kľúč).
    #[test]
    fn h499_subor_kluca() {
        let k = kluc(1);
        let t = k.do_textu();
        assert!(KlucKrabicky::z_textu(&t).unwrap().rovnaky(&k));
        // konce riadkov Windows nevadia
        let crlf = String::from_utf8(t.clone()).unwrap().replace('\n', "\r\n");
        assert!(KlucKrabicky::z_textu(crlf.as_bytes()).unwrap().rovnaky(&k));
        // každý bajt okrem poznámky a konca posledného riadka
        let od = t.iter().position(|&b| b == b'\n').unwrap() + 1;
        for i in od..t.len() - 1 {
            let mut z = t.clone();
            z[i] ^= 1;
            assert!(KlucKrabicky::z_textu(&z).is_err(), "bajt {i}");
            assert!(KlucKrabicky::z_textu(&t[..i]).is_err(), "skrátený na {i}");
        }
        assert_eq!(KlucKrabicky::z_textu(b"").unwrap_err(), ChybaKluca::Poskodeny);
        assert_eq!(KlucKrabicky::z_textu(&[0; 512]).unwrap_err(), ChybaKluca::Poskodeny);
        let dvakrat = [t.clone(), t.clone()].concat();
        assert_eq!(KlucKrabicky::z_textu(&dvakrat).unwrap_err(), ChybaKluca::Poskodeny);
        let nova = String::from_utf8(t).unwrap().replace("verzia=1", "verzia=2");
        assert_eq!(KlucKrabicky::z_textu(nova.as_bytes()).unwrap_err(), ChybaKluca::Verzia);
    }

    /// **H499:** verejný skúšobný kľúč zo vzorov ani nenáhodná hodnota sa nedajú použiť (ani zo súboru); `Debug`
    /// kľúč nevypíše; dva kľúče sa líšia aj pseudonymom.
    #[test]
    fn h499_skusobny_kluc_neplati() {
        for k in [VEREJNY_SKUSOBNY, [0; 32], [0xff; 32]] {
            let v = KlucKrabicky::z_casti("0123456789abcdef".into(), k);
            assert_eq!(v.unwrap_err(), ChybaKluca::Skusobny);
            let mut t = jadro_suboru("0123456789abcdef", &k);
            let s = sucet(&t);
            t.extend_from_slice(format!("sucet={s}\n").as_bytes());
            assert_eq!(KlucKrabicky::z_textu(&t).unwrap_err(), ChybaKluca::Skusobny);
        }
        let (a, b) = (kluc(1), kluc(2));
        assert!(!a.rovnaky(&b) && a.rovnaky(&a.clone()));
        assert_ne!(a.pseudonym(), b.pseudonym());
        assert_eq!(format!("{a:?}"), format!("KlucKrabicky({}, tajné)", a.pseudonym()));
        assert_eq!(KlucKrabicky::z_casti("0123".into(), [7; 32]).unwrap_err(), ChybaKluca::Poskodeny);
    }

    /// **H499:** správa jednej krabičky sa otvorí len jej kľúčom; kľúč pre relé je iný ako `K` a pre každú krabičku iný.
    #[test]
    fn h499_sprava_len_svojim_klucom() {
        let (a, b) = (kluc(3), kluc(4));
        let r = a.zasifruj(&[9; 16], 5, "hlasenie=1\n").unwrap();
        let s = a.desifruj(&r).unwrap();
        assert_eq!((s.pseudonym.as_str(), s.pocitadlo, s.text.as_str()), (a.pseudonym(), 5, "hlasenie=1\n"));
        assert_eq!(b.desifruj(&r), Err(Chyba::Znacka));
        assert!(a.kluc_rele() != a.k && a.kluc_rele() != b.kluc_rele());
    }
}
