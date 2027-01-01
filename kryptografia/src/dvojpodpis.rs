//! **Dvojitý podpis aktualizácií** (H500): ECDSA P-384 so SHA-384 a SLH-DSA-SHA2-128s nad tými istými bajtmi.
//! **Platí, len ak sedia oba** – kým odoláva aspoň jeden z nich, podpis sa nedá vyrobiť bez tajných kľúčov.
//!
//! Jedno miesto overenia pre všetky projekty vlastníka; modul stojí len na moduloch tohto balíka ([`crate::p384`],
//! [`crate::slhdsa`], [`crate::ec`], [`crate::sha2`], [`crate::hmac`], [`crate::velke`]) a nemá iné závislosti.
//! Presný opis s príkladom: `docs/dvojpodpis.md`.
//!
//! **Čo sa podpisuje:** `B = kontext ‖ 0x0A ‖ správa`. Kontext je krátky text ASCII bez riadiacich znakov, preto prvý
//! bajt 0x0A vždy oddeľuje kontext od správy a dve rôzne dvojice (kontext, správa) nikdy nedajú rovnaké B.
//!
//! - ECDSA P-384 podpíše SHA-384(B);
//! - SLH-DSA-SHA2-128s podpíše B v čistom režime FIPS 205 a **ten istý kontext** dostane aj ako kontext normy.
//!
//! **Súbor podpisu** – presne tri riadky v tomto poradí, každý ukončený jedným 0x0A, nič navyše:
//!
//! ```text
//! alg=ecdsa-p384-sha384+slh-dsa-sha2-128s
//! p384=<r ‖ s, 96 bajtov, 192 malých šestnástkových číslic>
//! slhdsa=<7 856 bajtov, base64 podľa RFC 4648 kap. 4 s výplňou, 10 476 znakov>
//! ```
//!
//! Rozbor je prísny ([`rozober`]): chýbajúci, dvojitý, prehodený či neznámy riadok, medzery, CRLF, veľké číslice
//! a iný ako najkratší jednoznačný zápis base64 sú chyba – jeden podpis má práve jeden zápis.

use crate::sha2::{Sha256, Sha384};
use crate::{Odtlacok, ec, p384, slhdsa, zotri};

/// Hodnota riadku `alg=`.
pub const ALG: &str = "ecdsa-p384-sha384+slh-dsa-sha2-128s";

/// Kontext podpisu stavu kanála krabičiek u používateľa.
pub const KONTEXT_KANAL: &str = "ORCHIDEA kanal pouzivatel v2";
/// Kontext podpisu stavu kanála **záložnou sadou** – platí len na vydanie, ktoré mení kľúče (H506).
pub const KONTEXT_ZMENA_KLUCOV: &str = "ORCHIDEA zmena klucov kanala v1";
/// Kontext podpisu popisu balíka zberača.
pub const KONTEXT_BALIK: &str = "ORCHIDEA balik zberaca v2";
/// Kontext podpisu programov pre Windows.
pub const KONTEXT_WINDOWS: &str = "ORCHIDEA windows v2";

const P384_B: usize = 96;
const P384_ZNAKOV: usize = 2 * P384_B;
const SLHDSA_ZNAKOV: usize = slhdsa::PODPIS_B.div_ceil(3) * 4;
/// Presná dĺžka súboru podpisu v bajtoch (všetky polia majú pevnú dĺžku).
pub const TEXT_B: usize = ("alg=".len() + ALG.len() + 1)
    + ("p384=".len() + P384_ZNAKOV + 1)
    + ("slhdsa=".len() + SLHDSA_ZNAKOV + 1);
/// Dĺžka náhody pre tvorbu oboch párov kľúčov ([`TajneKluce::z_nahody`]).
pub const NAHODA_KLUCOV_B: usize = 56 + slhdsa::SEMENA_B;
/// Dĺžka uložených tajných kľúčov ([`TajneKluce::do_bajtov`]).
pub const TAJNE_B: usize = 48 + slhdsa::TAJNY_B;

/// Verejné kľúče šestnástkovo – konštanty v programe. **Prázdny text = kľúč nie je nastavený a nič neplatí.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerejneKluce<'a> {
    /// nekomprimovaný bod P-384 (04 ‖ X ‖ Y, 97 bajtov, 194 číslic)
    pub p384: &'a str,
    /// PK.seed ‖ PK.root (32 bajtov, 64 číslic)
    pub slhdsa: &'a str,
}

impl VerejneKluce<'_> {
    /// Oba kľúče sú vyplnené.
    pub fn nastavene(&self) -> bool {
        !self.p384.is_empty() && !self.slhdsa.is_empty()
    }
}

/// **Verejné skúšobné semeno** (bajty 0, 1, 2 … 103) – z neho sú kľúče vzorov v `docs/dvojpodpis.md` a skúškach. Tajná
/// časť je tým verejná, preto týmito kľúčmi nesmie nič ostré overovať ([`su_skusobne`]).
pub const SKUSOBNE_SEMENO: [u8; NAHODA_KLUCOV_B] = {
    let mut v = [0u8; NAHODA_KLUCOV_B];
    let mut i = 0;
    while i < NAHODA_KLUCOV_B {
        v[i] = i as u8;
        i += 1;
    }
    v
};

/// Verejné kľúče zo [`SKUSOBNE_SEMENO`].
pub const SKUSOBNE_KLUCE: VerejneKluce<'static> = VerejneKluce {
    p384: "044f2f5995f0a37c802ba745bf0a0b63b475e4708080c74b6ef2a7a5973ff76580675ed25221efd305cbeb8db06204e2b7a3c1cd4b2e0b432199bbf451d965fc07a4a7233b3e3177bfcdfc165c3e7c6e6bb1c885dfcc27e8812d3b7079a40ab980",
    slhdsa: "58595a5b5c5d5e5f6061626364656667eb2ec749d8660b3ffaccbd5914c4b0f0",
};

/// Je niektorý z kľúčov verejný skúšobný? Miesto s ostrými kľúčmi to stráži už pri preklade:
/// `const _: () = assert!(!dvojpodpis::su_skusobne(&VEREJNE_KLUCE));`
pub const fn su_skusobne(k: &VerejneKluce<'_>) -> bool {
    maju_spolocny(k, &SKUSOBNE_KLUCE)
}

/// Majú dve sady spoločný niektorý z kľúčov? Prázdny kľúč sa neráta. Dve sady vydavateľa nesmú mať spoločnú ani
/// polovicu – inak by strata jednej oslabila aj druhú (H506).
pub const fn maju_spolocny(a: &VerejneKluce<'_>, b: &VerejneKluce<'_>) -> bool {
    const fn rovnaky(a: &str, b: &str) -> bool {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        if a.is_empty() || a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if !a[i].eq_ignore_ascii_case(&b[i]) {
                return false;
            }
            i += 1;
        }
        true
    }
    rovnaky(a.p384, b.p384) || rovnaky(a.slhdsa, b.slhdsa)
}

/// Prečo podpis neplatí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chyba {
    /// v programe nie sú oba verejné kľúče
    BezKlucov,
    /// verejný kľúč nemá správny tvar (chyba programu)
    Kluc(&'static str),
    /// kontext je prázdny, dlhší ako 255 bajtov alebo má iné znaky ako viditeľné ASCII a medzeru
    Kontext,
    /// súbor podpisu nemá predpísaný tvar
    Tvar(&'static str),
    /// aspoň jeden podpis nesedí (`true` = tento sedí)
    Nesedi { p384: bool, slhdsa: bool },
}

impl std::fmt::Display for Chyba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let slovo = |b: bool| if b { "sedí" } else { "nesedí" };
        match self {
            Chyba::BezKlucov => write!(f, "verejné kľúče nie sú v programe nastavené"),
            Chyba::Kluc(k) => write!(f, "verejný kľúč {k} v programe nemá správny tvar"),
            Chyba::Kontext => write!(f, "neplatný kontext podpisu"),
            Chyba::Tvar(t) => write!(f, "súbor podpisu: {t}"),
            Chyba::Nesedi { p384, slhdsa } => {
                write!(f, "podpis nesedí (ECDSA P-384 {}, SLH-DSA {})", slovo(*p384), slovo(*slhdsa))
            }
        }
    }
}

impl std::error::Error for Chyba {}

// ---- zápisy ----

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Presne `D` bajtov z malých šestnástkových číslic.
fn z_hex<const D: usize>(t: &str) -> Option<[u8; D]> {
    let cislica = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let b = t.as_bytes();
    if b.len() != 2 * D {
        return None;
    }
    let mut v = [0u8; D];
    for (x, d) in v.iter_mut().zip(b.chunks_exact(2)) {
        *x = (cislica(d[0])? << 4) | cislica(d[1])?;
    }
    Some(v)
}

/// Abeceda base64 (RFC 4648, tabuľka 1).
const ABECEDA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(b: &[u8]) -> String {
    let mut v = String::with_capacity(b.len().div_ceil(3) * 4);
    for t in b.chunks(3) {
        let c = t.iter().fold(0u32, |s, &x| (s << 8) | u32::from(x)) << (8 * (3 - t.len()));
        for i in 0..4 {
            let znak = if i <= t.len() { ABECEDA[(c >> (18 - 6 * i)) as usize & 63] } else { b'=' };
            v.push(char::from(znak));
        }
    }
    v
}

/// Bajty z base64 – prísne: násobok štyroch znakov, výplň len na konci a nevyužité bity nulové.
fn z_base64(t: &str) -> Option<Vec<u8>> {
    let b = t.as_bytes();
    if !b.len().is_multiple_of(4) {
        return None;
    }
    let vypln = b.iter().rev().take(2).take_while(|&&c| c == b'=').count();
    let mut v = Vec::with_capacity(b.len() / 4 * 3);
    for (i, s) in b[..b.len() - vypln].chunks(4).enumerate() {
        let mut c = 0u32;
        for &z in s {
            c = (c << 6) | ABECEDA.iter().position(|&a| a == z)? as u32;
        }
        c <<= 6 * (4 - s.len());
        let n = s.len() - 1;
        if n == 0 || (n < 3 && (c << (8 + 8 * n)) != 0) || (n < 3 && 4 * (i + 1) != b.len()) {
            return None;
        }
        v.extend_from_slice(&c.to_be_bytes()[1..1 + n]);
    }
    Some(v)
}

/// Podpisovaný odtlačok pre ECDSA a podpisovaná správa B pre SLH-DSA; `None` = neplatný kontext.
fn sprava_b(kontext: &str, sprava: &[u8]) -> Option<Vec<u8>> {
    let k = kontext.as_bytes();
    if k.is_empty() || k.len() > slhdsa::KONTEXT_NAJVIAC_B || !k.iter().all(|c| (0x20..=0x7e).contains(c)) {
        return None;
    }
    let mut b = Vec::with_capacity(k.len() + 1 + sprava.len());
    b.extend_from_slice(k);
    b.push(b'\n');
    b.extend_from_slice(sprava);
    Some(b)
}

// ---- súbor podpisu ----

/// Dvojica podpisov zo súboru: r ‖ s a bajty SLH-DSA.
type Dvojica = ([u8; P384_B], Vec<u8>);

/// Prísny rozbor súboru podpisu (tvar je v opise modulu).
pub fn rozober(podpis: &str) -> Result<Dvojica, Chyba> {
    let telo = podpis.strip_suffix('\n').ok_or(Chyba::Tvar("chýba koniec posledného riadku"))?;
    let mut riadky = telo.split('\n');
    let mut pole = |meno: &str, chyba: &'static str| {
        riadky.next().and_then(|r| r.strip_prefix(meno)?.strip_prefix('=')).ok_or(Chyba::Tvar(chyba))
    };
    let alg = pole("alg", "1. riadok nie je alg=")?;
    let p = pole("p384", "2. riadok nie je p384=")?;
    let s = pole("slhdsa", "3. riadok nie je slhdsa=")?;
    if riadky.next().is_some() {
        return Err(Chyba::Tvar("má viac ako tri riadky"));
    }
    if alg != ALG {
        return Err(Chyba::Tvar("neznámy algoritmus"));
    }
    let p = z_hex(p).ok_or(Chyba::Tvar("p384 nemá 192 malých šestnástkových číslic"))?;
    let s = z_base64(s).filter(|s| s.len() == slhdsa::PODPIS_B);
    Ok((p, s.ok_or(Chyba::Tvar("slhdsa nie je 7856 bajtov v base64"))?))
}

/// Súbor podpisu z oboch podpisov (opak [`rozober`]).
pub fn do_textu(p384: &[u8; P384_B], slhdsa: &[u8]) -> String {
    format!("alg={ALG}\np384={}\nslhdsa={}\n", hex(p384), base64(slhdsa))
}

/// **Overí dvojitý podpis** `podpis` (text súboru) správy `sprava` v kontexte `kontext`. `Ok` len vtedy, keď sú
/// nastavené oba verejné kľúče, súbor má presný tvar a **sedia oba podpisy**. Pracuje len s verejnými údajmi.
pub fn over(kluce: &VerejneKluce<'_>, kontext: &str, sprava: &[u8], podpis: &str) -> Result<(), Chyba> {
    if !kluce.nastavene() {
        return Err(Chyba::BezKlucov);
    }
    let kp: [u8; 97] = z_hex(kluce.p384).filter(|k: &[u8; 97]| k[0] == 4).ok_or(Chyba::Kluc("P-384"))?;
    let ks: [u8; slhdsa::VEREJNY_B] = z_hex(kluce.slhdsa).ok_or(Chyba::Kluc("SLH-DSA"))?;
    let b = sprava_b(kontext, sprava).ok_or(Chyba::Kontext)?;
    let (p, s) = rozober(podpis)?;
    let p384 = ec::over(ec::Krivka::P384, &kp, &Sha384::z(&b), &p[..48], &p[48..]).is_ok();
    let slhdsa = slhdsa::over(&ks, kontext.as_bytes(), &b, &s);
    if p384 && slhdsa { Ok(()) } else { Err(Chyba::Nesedi { p384, slhdsa }) }
}

// ---- tajná časť (len nástroj vydania na počítači vlastníka) ----

/// Tajné kľúče oboch podpisov. `Debug` ich nevypíše, pri zahodení sa prepíšu nulami.
pub struct TajneKluce {
    p384: [u8; 48],
    slhdsa: [u8; slhdsa::TAJNY_B],
}

impl std::fmt::Debug for TajneKluce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TajneKluce(…)")
    }
}

impl Drop for TajneKluce {
    fn drop(&mut self) {
        zotri(&mut self.p384);
        zotri(&mut self.slhdsa);
    }
}

impl TajneKluce {
    /// Oba páry z náhody operačného systému: 56 bajtov pre P-384 (FIPS 186-5 A.2.1) a 48 bajtov semien SLH-DSA.
    pub fn z_nahody(nahoda: &[u8; NAHODA_KLUCOV_B]) -> TajneKluce {
        let (mut a, mut b) = ([0u8; 56], [0u8; slhdsa::SEMENA_B]);
        a.copy_from_slice(&nahoda[..56]);
        b.copy_from_slice(&nahoda[56..]);
        let t = TajneKluce { p384: p384::tajny_kluc(&a), slhdsa: slhdsa::kluce_zo_semien(&b).0 };
        zotri(&mut a);
        zotri(&mut b);
        t
    }

    /// Uložené bajty: tajný kľúč P-384 (48) ‖ tajný kľúč SLH-DSA (64). **Len do chráneného súboru.**
    pub fn do_bajtov(&self) -> [u8; TAJNE_B] {
        let mut v = [0u8; TAJNE_B];
        v[..48].copy_from_slice(&self.p384);
        v[48..].copy_from_slice(&self.slhdsa);
        v
    }

    /// Kľúče z uložených bajtov; overí rozsah kľúča P-384 a že koreň SLH-DSA patrí k semenám.
    pub fn z_bajtov(b: &[u8]) -> Option<TajneKluce> {
        if b.len() != TAJNE_B {
            return None;
        }
        let mut t = TajneKluce { p384: [0; 48], slhdsa: [0; slhdsa::TAJNY_B] };
        t.p384.copy_from_slice(&b[..48]);
        t.slhdsa.copy_from_slice(&b[48..]);
        slhdsa::verejny_kluc(&t.slhdsa)?;
        p384::podpis_ecdsa(&t.p384, &[0; 48])?;
        Some(t)
    }

    /// Verejné kľúče šestnástkovo: (P-384, SLH-DSA) – polia [`VerejneKluce`].
    pub fn verejne(&self) -> (String, String) {
        (hex(&p384::verejny_kluc(&self.p384)), hex(&self.slhdsa[slhdsa::TAJNY_B - slhdsa::VEREJNY_B..]))
    }

    /// Krátky odtlačok verejných kľúčov na porovnanie očami (prvých 8 bajtov SHA-256, štyri skupiny).
    pub fn odtlacok(&self) -> String {
        let (p, s) = self.verejne();
        odtlacok_klucov(&VerejneKluce { p384: &p, slhdsa: &s })
    }

    /// Podpíše správu oboma kľúčmi → text súboru podpisu. `nahoda` = 16 náhodných bajtov zo systému (SLH-DSA).
    /// Hotový text sa ešte raz overí celou cestou [`over`]; `None` = neplatný kontext alebo chyba výpočtu.
    pub fn podpis(&self, kontext: &str, sprava: &[u8], nahoda: &[u8; slhdsa::NAHODA_B]) -> Option<String> {
        let b = sprava_b(kontext, sprava)?;
        let mut h = [0u8; 48];
        h.copy_from_slice(&Sha384::z(&b));
        let p = p384::podpis_ecdsa(&self.p384, &h)?;
        let s = slhdsa::podpis(&self.slhdsa, kontext.as_bytes(), &b, Some(nahoda))?;
        let text = do_textu(&p, &s);
        let (vp, vs) = self.verejne();
        over(&VerejneKluce { p384: &vp, slhdsa: &vs }, kontext, sprava, &text).ok().map(|()| text)
    }
}

/// Skontroluje verejné kľúče bez podpisu: presná dĺžka, malé šestnástkové číslice, bod P-384 na krivke. Verejný kľúč
/// SLH-DSA je ľubovoľných 32 bajtov – preklep v ňom ukáže až odtlačok ([`odtlacok_klucov`]) alebo podpis.
pub fn skontroluj_kluce(k: &VerejneKluce<'_>) -> Result<(), Chyba> {
    if !k.nastavene() {
        return Err(Chyba::BezKlucov);
    }
    let kp: [u8; 97] = z_hex(k.p384).ok_or(Chyba::Kluc("P-384"))?;
    z_hex::<{ slhdsa::VEREJNY_B }>(k.slhdsa).ok_or(Chyba::Kluc("SLH-DSA"))?;
    // tá istá cesta ako pri overovaní podpisu: kľúč posúdi skôr ako podpis (1, 1), ktorý neplatí
    match ec::over(ec::Krivka::P384, &kp, &[0; 48], &[1], &[1]) {
        Err(ec::Chyba::ZlyKluc) => Err(Chyba::Kluc("P-384")),
        _ => Ok(()),
    }
}

/// Krátky odtlačok dvojice verejných kľúčov (`xxxx-xxxx-xxxx-xxxx`): SHA-256(P-384 ‖ 0x0A ‖ SLH-DSA) nad zápisom
/// šestnástkovo. Len na porovnanie očami.
pub fn odtlacok_klucov(k: &VerejneKluce<'_>) -> String {
    let h = Sha256::z(format!("{}\n{}", k.p384, k.slhdsa).as_bytes());
    h[..8].chunks_exact(2).map(hex).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod skusky {
    use super::*;
    use std::sync::OnceLock;

    /// Verejné skúšobné kľúče zo známych bajtov – nikdy nie kľúče vydavateľa.
    fn kluce(i: u8) -> TajneKluce {
        TajneKluce::z_nahody(&std::array::from_fn(|j| (j as u8).wrapping_mul(31) ^ i))
    }

    const SPRAVA: &[u8] = b"kanal=pouzivatel-stabilne\nverzia=abc1234\n";

    /// Jeden podpis pre všetky skúšky (podpis SLH-DSA trvá najdlhšie): verejné kľúče a text.
    fn vzor() -> &'static (String, String, String) {
        static V: OnceLock<(String, String, String)> = OnceLock::new();
        V.get_or_init(|| {
            let t = kluce(1);
            let (p, s) = t.verejne();
            (p, s, t.podpis(KONTEXT_KANAL, SPRAVA, &[9; 16]).unwrap())
        })
    }

    fn verejne() -> VerejneKluce<'static> {
        VerejneKluce { p384: &vzor().0, slhdsa: &vzor().1 }
    }

    fn nesedi(r: Result<(), Chyba>) -> (bool, bool) {
        match r {
            Err(Chyba::Nesedi { p384, slhdsa }) => (p384, slhdsa),
            iny => panic!("čakal sa nesúlad podpisu, je {iny:?}"),
        }
    }

    #[test]
    fn dobry_podpis_a_tvar() {
        let text = &vzor().2;
        assert_eq!(over(&verejne(), KONTEXT_KANAL, SPRAVA, text), Ok(()));
        assert_eq!(text.len(), TEXT_B);
        assert_eq!(TEXT_B, 10_722);
        let (p, s) = rozober(text).unwrap();
        assert_eq!(&do_textu(&p, &s), text, "tam a späť");
        assert!(text.starts_with("alg=ecdsa-p384-sha384+slh-dsa-sha2-128s\np384="));
        assert_eq!(text.lines().count(), 3);
    }

    /// **H503:** preklep v kľúči P-384 (bod mimo krivky), veľké číslice, zlá dĺžka či predpona sa zistia bez podpisu;
    /// zmena ktoréhokoľvek kľúča zmení odtlačok.
    #[test]
    fn h503_kontrola_verejnych_klucov() {
        let v = verejne();
        assert_eq!(skontroluj_kluce(&v), Ok(()));
        assert_eq!(skontroluj_kluce(&SKUSOBNE_KLUCE), Ok(()));
        let zmen = |t: &str, i: usize| {
            let mut b = t.as_bytes().to_vec();
            b[i] = if b[i] == b'0' { b'1' } else { b'0' };
            String::from_utf8(b).unwrap()
        };
        for i in [2, 97, 98, 193] {
            let p = zmen(v.p384, i);
            let zly = VerejneKluce { p384: &p, ..v };
            assert_eq!(skontroluj_kluce(&zly), Err(Chyba::Kluc("P-384")), "číslica {i}");
            assert_ne!(odtlacok_klucov(&zly), odtlacok_klucov(&v));
        }
        let (velke, bez04, sv) = (v.p384.to_uppercase(), zmen(v.p384, 1), v.slhdsa.to_uppercase());
        for p384 in [&velke, &bez04, &v.p384[2..]] {
            assert_eq!(skontroluj_kluce(&VerejneKluce { p384, ..v }), Err(Chyba::Kluc("P-384")));
        }
        for slhdsa in [&sv, &v.slhdsa[2..]] {
            assert_eq!(skontroluj_kluce(&VerejneKluce { slhdsa, ..v }), Err(Chyba::Kluc("SLH-DSA")));
        }
        assert_eq!(skontroluj_kluce(&VerejneKluce { p384: "", ..v }), Err(Chyba::BezKlucov));
        let s = zmen(v.slhdsa, 63);
        assert_ne!(odtlacok_klucov(&VerejneKluce { slhdsa: &s, ..v }), odtlacok_klucov(&v));
    }

    /// Platia len oba: zmenený bit v ktoromkoľvek z podpisov, vymenený jeden podpis, iný kontext, správa, kľúč.
    #[test]
    fn platia_len_oba() {
        let v = verejne();
        let (p, s) = rozober(&vzor().2).unwrap();
        for i in [0, 47, 48, 95] {
            let mut zly = p;
            zly[i] ^= 1;
            assert_eq!(
                nesedi(over(&v, KONTEXT_KANAL, SPRAVA, &do_textu(&zly, &s))),
                (false, true),
                "bajt {i}"
            );
        }
        for i in [0, 3000, slhdsa::PODPIS_B - 1] {
            let mut zly = s.clone();
            zly[i] ^= 0x80;
            assert_eq!(
                nesedi(over(&v, KONTEXT_KANAL, SPRAVA, &do_textu(&p, &zly))),
                (true, false),
                "bajt {i}"
            );
        }
        assert_eq!(nesedi(over(&v, KONTEXT_KANAL, SPRAVA, &do_textu(&[0; 96], &s))), (false, true));
        // vymenené kontexty a hranica medzi kontextom a správou
        for k in [KONTEXT_BALIK, KONTEXT_WINDOWS, "ORCHIDEA kanal pouzivatel v1"] {
            assert_eq!(nesedi(over(&v, k, SPRAVA, &vzor().2)), (false, false), "{k}");
        }
        // iná správa, skrátená, predĺžená
        for m in [&SPRAVA[1..], &SPRAVA[..SPRAVA.len() - 1], &[SPRAVA, b"\n"].concat(), b""] {
            assert_eq!(nesedi(over(&v, KONTEXT_KANAL, m, &vzor().2)), (false, false));
        }
        // iný verejný kľúč – jeden aj druhý
        let (p2, s2) = kluce(2).verejne();
        let text = &vzor().2;
        let jeden = VerejneKluce { p384: &p2, ..v };
        assert_eq!(nesedi(over(&jeden, KONTEXT_KANAL, SPRAVA, text)), (false, true));
        let druhy = VerejneKluce { slhdsa: &s2, ..v };
        assert_eq!(nesedi(over(&druhy, KONTEXT_KANAL, SPRAVA, text)), (true, false));
    }

    #[test]
    fn prazdne_a_zle_kluce() {
        let text = &vzor().2;
        let v = verejne();
        for k in [
            VerejneKluce { p384: "", slhdsa: "" },
            VerejneKluce { p384: "", ..v },
            VerejneKluce { slhdsa: "", ..v },
        ] {
            assert!(!k.nastavene());
            assert_eq!(over(&k, KONTEXT_KANAL, SPRAVA, text), Err(Chyba::BezKlucov));
        }
        let komprimovany = format!("02{}", &v.p384[2..]);
        for zly in [&v.p384[2..], &komprimovany, "04", &v.p384.to_uppercase()] {
            let k = VerejneKluce { p384: zly, ..v };
            assert_eq!(over(&k, KONTEXT_KANAL, SPRAVA, text), Err(Chyba::Kluc("P-384")));
        }
        for zly in [&v.slhdsa[2..], "00"] {
            let k = VerejneKluce { slhdsa: zly, ..v };
            assert_eq!(over(&k, KONTEXT_KANAL, SPRAVA, text), Err(Chyba::Kluc("SLH-DSA")));
        }
        // bod mimo krivky má správny tvar, ale nič ním neprejde
        let mimo = format!("04{}", "11".repeat(96));
        let k = VerejneKluce { p384: &mimo, ..v };
        assert_eq!(nesedi(over(&k, KONTEXT_KANAL, SPRAVA, text)), (false, true));
        // kontext: prázdny, s koncom riadku, s diakritikou, pridlhý
        for zly in ["", "a\nb", "č", &"a".repeat(256)] {
            assert_eq!(over(&v, zly, SPRAVA, text), Err(Chyba::Kontext));
            assert!(kluce(1).podpis(zly, SPRAVA, &[0; 16]).is_none());
        }
    }

    /// Prísny rozbor súboru: chýbajúci, dvojitý, prehodený, neznámy riadok, komentár, konce riadkov, dĺžky, base64.
    #[test]
    fn prisny_rozbor() {
        let text = &vzor().2;
        let r: Vec<&str> = text.lines().collect();
        let spoj = |r: &[&str]| format!("{}\n", r.join("\n"));
        let [a, p, s] = r[..] else { panic!("tri riadky") };
        let zle = |t: &str, co: &str| {
            assert!(matches!(rozober(t), Err(Chyba::Tvar(_))), "{co}");
            assert!(matches!(over(&verejne(), KONTEXT_KANAL, SPRAVA, t), Err(Chyba::Tvar(_))), "{co}");
        };
        assert!(rozober(&spoj(&[a, p, s])).is_ok());
        for (co, riadky) in [
            ("bez alg", &[p, s][..]),
            ("bez p384", &[a, s]),
            ("bez slhdsa", &[a, p]),
            ("dvojitý alg", &[a, a, p, s]),
            ("dvojitý p384", &[a, p, p, s]),
            ("dvojitý slhdsa", &[a, p, s, s]),
            ("iné poradie", &[a, s, p]),
            ("neznámy riadok", &[a, p, s, "x=1"]),
            ("komentár", &["# podpis", a, p, s]),
            ("prázdny riadok na konci", &[a, p, s, ""]),
            ("prázdny riadok", &[a, "", p, s]),
            ("len P-256", &["alg=ecdsa-p256-sha256", p, s]),
            ("len jeden algoritmus", &["alg=ecdsa-p384-sha384", p, s]),
            ("medzera", &[&format!("{a} "), p, s]),
            ("krátky p384", &[a, &p[..p.len() - 2], s]),
            ("dlhý p384", &[a, &format!("{p}00"), s]),
            ("veľké číslice", &[a, &format!("p384={}", p[5..].to_uppercase()), s]),
            ("krátky slhdsa", &[a, p, &s[..s.len() - 4]]),
            ("bez výplne", &[a, p, s.trim_end_matches('=')]),
            ("dlhý slhdsa", &[a, p, &format!("slhdsa={}", base64(&[1; slhdsa::PODPIS_B + 1]))]),
            ("prázdny slhdsa", &[a, p, "slhdsa="]),
        ] {
            zle(&spoj(riadky), co);
        }
        zle(text.trim_end(), "bez konca riadku");
        zle(&text.replace('\n', "\r\n"), "CRLF");
        zle(&format!("\u{feff}{text}"), "BOM");
        zle("", "prázdny súbor");
        zle("\n", "len koniec riadku");
    }

    /// base64 proti vzorom RFC 4648 kap. 10; jednoznačnosť zápisu (nevyužité bity, výplň).
    #[test]
    fn base64_rfc4648() {
        for (b, t) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(b.as_bytes()), t);
            assert_eq!(z_base64(t).unwrap(), b.as_bytes());
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
        for zle in ["Zh==", "Zm9=", "Zg=", "Zg", "Z===", "====", "Zg==Zg==", "Zm9v\n", "Zm-v", "=m9v", "Zm=v"]
        {
            assert!(z_base64(zle).is_none(), "{zle}");
        }
    }

    /// Verejné skúšobné kľúče patria k verejnému semenu a dajú sa rozpoznať (ostré miesta ich pri preklade odmietnu).
    #[test]
    fn skusobne_kluce() {
        let (p, s) = TajneKluce::z_nahody(&SKUSOBNE_SEMENO).verejne();
        assert_eq!((p.as_str(), s.as_str()), (SKUSOBNE_KLUCE.p384, SKUSOBNE_KLUCE.slhdsa));
        assert!(su_skusobne(&SKUSOBNE_KLUCE));
        assert!(su_skusobne(&VerejneKluce { p384: "", ..SKUSOBNE_KLUCE }));
        let prazdne = VerejneKluce { p384: "", slhdsa: "" };
        assert!(!su_skusobne(&verejne()) && !su_skusobne(&prazdne));
        // H506: spoločná stačí jedna polovica, prázdne sa nerátajú
        let pol = VerejneKluce { slhdsa: SKUSOBNE_KLUCE.slhdsa, ..verejne() };
        assert!(maju_spolocny(&pol, &SKUSOBNE_KLUCE) && maju_spolocny(&pol, &verejne()));
        assert!(!maju_spolocny(&verejne(), &SKUSOBNE_KLUCE) && !maju_spolocny(&prazdne, &prazdne));
    }

    /// Tajné kľúče: uložiť a načítať, poškodené sa odmietnu, `Debug` nič neprezradí.
    #[test]
    fn tajne_kluce() {
        let t = kluce(3);
        let b = t.do_bajtov();
        let t2 = TajneKluce::z_bajtov(&b).unwrap();
        assert_eq!((t2.do_bajtov(), t2.verejne()), (b, t.verejne()));
        assert_eq!(t.odtlacok().len(), 19);
        assert_ne!(t.odtlacok(), kluce(4).odtlacok());
        assert_eq!(format!("{t:?}"), "TajneKluce(…)");
        for i in [48, 90, TAJNE_B - 1] {
            let mut zle = b;
            zle[i] ^= 1;
            let z = TajneKluce::z_bajtov(&zle);
            // semeno SK.prf (64–79) do koreňa nevstupuje – inde sa zmena pozná
            assert!(z.is_none(), "zmenený bajt {i}");
        }
        assert!(TajneKluce::z_bajtov(&[0; TAJNE_B]).is_none());
        assert!(TajneKluce::z_bajtov(&b[1..]).is_none());
    }

    /// Časy na tomto stroji: `cargo test --release -p orchidea-kryptografia cas_dvojpodpisu -- --nocapture`.
    #[test]
    fn cas_dvojpodpisu() {
        let t = kluce(1);
        let h = [7u8; 48];
        let zmeraj = |n: u32, f: &mut dyn FnMut()| {
            let z = std::time::Instant::now();
            (0..n).for_each(|_| f());
            z.elapsed() / n
        };
        let (kp, _) = t.verejne();
        let kp: [u8; 97] = z_hex(&kp).unwrap();
        let mut p = [0u8; 96];
        let podpis = zmeraj(5, &mut || p = p384::podpis_ecdsa(&t.p384, &h).unwrap());
        let overenie =
            zmeraj(5, &mut || assert!(ec::over(ec::Krivka::P384, &kp, &h, &p[..48], &p[48..]).is_ok()));
        let _ = vzor(); // podpis vzoru sa do času neráta
        let oba = zmeraj(5, &mut || {
            assert_eq!(over(&verejne(), KONTEXT_KANAL, SPRAVA, &vzor().2), Ok(()));
        });
        println!(
            "ECDSA P-384: podpis s kontrolou {podpis:?}, overenie {overenie:?}; dvojitý podpis: overenie {oba:?}"
        );
    }
}
