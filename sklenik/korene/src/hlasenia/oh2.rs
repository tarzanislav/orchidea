//! **H499 – nový tvar hlásení OH2** (spoločné tajomstvo krabičky a počítača vlastníka).
//!
//! Riadok pre relé (len ASCII, bez nového riadka na konci, najviac [`NAJVIAC_SPRAVA_B`]):
//!
//! ```text
//! OH2 <pseudonym: 16 malých šestnástkových> <base64url bez „=“: S (16 B) ‖ šifra ‖ značka (16 B)>
//! ```
//!
//! - `K` – 32 náhodných bajtov, ktoré pozná len krabička a počítač vlastníka ([`super::kluc::KlucKrabicky`]);
//! - kľúč správy: HKDF-SHA-256 (RFC 5869) so soľou [`SOL`] a info `"sprava" ‖ S` → 44 B = kľúč AES-256 (32 B) ‖
//!   nonce (12 B); `S` je pre každú správu nové náhodné, preto má každá správa vlastný kľúč;
//! - AES-256-GCM (SP 800-38D), pridané údaje = `OH2 <pseudonym>`;
//! - vnútro = počítadlo (8 B, najvyšší bajt prvý) ‖ text UTF-8 (1 až [`NAJVIAC_TEXT_B`] bajtov);
//! - pôvod správy dokazuje značka GCM – samostatná pečať nie je;
//! - kľúč pre relé `K_rele` = HKDF s tou istou soľou a info `"rele"` ([`kluc_rele`]) – z neho sa `K` nedá získať.
//!
//! Skúšobné vzory: `sklenik/korene/tests/vzory/oh2.json` – nezávisle ich počíta `nastroje/vzory_oh2.py`.

use super::je_pseudonym;
use orchidea_kryptografia::aes::AesGcm;
use orchidea_kryptografia::hkdf;
use orchidea_kryptografia::sha2::Sha256;
use orchidea_pomocky::base64::{dekoduj_url, zakoduj_url};

/// Predpona správy (verzia tvaru 2).
pub const PREDPONA: &str = "OH2";
/// Soľ HKDF – oddelenie oblasti použitia a verzia.
pub const SOL: &[u8] = b"ORCHIDEA hlasenia v2";
/// Info HKDF kľúča pre relé.
const INFO_RELE: &[u8] = b"rele";
/// Začiatok info HKDF kľúča správy (za ním nasleduje `S`).
const INFO_SPRAVA: &[u8] = b"sprava";
/// Náhodná hodnota správy `S`.
pub const S_B: usize = 16;
/// Značka GCM.
pub const ZNACKA_B: usize = 16;
/// Počítadlo na začiatku vnútra.
const POCITADLO_B: usize = 8;
/// Najdlhší riadok (limit relé na jednu správu).
pub const NAJVIAC_SPRAVA_B: usize = 4096;
/// Najkratší riadok (text 1 B).
pub const NAJMENEJ_SPRAVA_B: usize = 76;
/// Najdlhší text: base64url(16 + 8 + 3 016 + 16) = 4 075 znakov a 21 B na začiatku → presne 4 096 B.
pub const NAJVIAC_TEXT_B: usize = 3016;
/// Dĺžka začiatku riadku `OH2 <pseudonym> `.
const ZACIATOK_B: usize = 21;

/// Prečo riadok neplatí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chyba {
    /// nemá tvar OH2 (predpona, pseudonym, dĺžka, znaky)
    Tvar,
    /// značka nesedí – iný kľúč alebo zmenená správa
    Znacka,
    /// značka sedí, ale text nie je UTF-8 (chyba odosielateľa)
    Text,
}

/// Prečo sa správa nezostavila.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChybaZostavenia {
    /// pseudonym nie je 16 malých šestnástkových číslic
    Pseudonym,
    /// text je prázdny alebo dlhší ako [`NAJVIAC_TEXT_B`]
    Dlzka,
}

/// Otvorená správa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprava {
    pub pseudonym: String,
    /// počítadlo krabičky – každá nová správa má vyššie
    pub pocitadlo: u64,
    pub text: String,
    /// značka GCM – rovnaká značka = tá istá správa poslaná znova
    pub znacka: [u8; ZNACKA_B],
}

/// Nahrádza nulami tajné bajty, ktoré už netreba (`black_box` – kompilátor zápis nevynechá).
pub(super) fn vymaz(b: &mut [u8]) {
    b.fill(0);
    std::hint::black_box(b);
}

/// HKDF-SHA-256 zo spoločného tajomstva a soli [`SOL`].
fn odvod<const N: usize>(k: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut prk = hkdf::extrahuj::<Sha256>(SOL, k);
    let mut okm = hkdf::rozsir::<Sha256>(&prk, info, N);
    let mut v = [0u8; N];
    v.copy_from_slice(&okm);
    vymaz(&mut prk);
    vymaz(&mut okm);
    v
}

/// **Kľúč krabičky pre relé** (`K_rele`): krabička sa ním relé preukáže; `K` sa z neho získať nedá.
pub fn kluc_rele(k: &[u8; 32]) -> [u8; 32] {
    odvod(k, INFO_RELE)
}

/// Kľúč AES-256 a nonce jednej správy.
fn kluc_spravy(k: &[u8; 32], s: &[u8; S_B]) -> ([u8; 32], [u8; 12]) {
    let mut info = [0u8; INFO_SPRAVA.len() + S_B];
    info[..INFO_SPRAVA.len()].copy_from_slice(INFO_SPRAVA);
    info[INFO_SPRAVA.len()..].copy_from_slice(s);
    let mut o: [u8; 44] = odvod(k, &info);
    let (mut kluc, mut nonce) = ([0u8; 32], [0u8; 12]);
    kluc.copy_from_slice(&o[..32]);
    nonce.copy_from_slice(&o[32..]);
    vymaz(&mut o);
    (kluc, nonce)
}

/// Pridané údaje GCM – začiatok riadku bez poslednej medzery.
fn pridane(pseudonym: &str) -> String {
    format!("{PREDPONA} {pseudonym}")
}

/// AES-256-GCM s kľúčom správy (32 B kľúč je vždy platný).
fn gcm(kluc: &mut [u8; 32]) -> AesGcm {
    let g = AesGcm::novy(kluc).expect("AES-256 má kľúč 32 B");
    vymaz(kluc);
    g
}

/// Zostaví riadok OH2. `s` – 16 nových náhodných bajtov pre každú správu; `pocitadlo` – [`dalsie_pocitadlo`],
/// už uložené. Znova poslaná správa je presne ten istý riadok – nikdy sa nezostavuje druhý raz.
pub fn zasifruj(
    k: &[u8; 32],
    pseudonym: &str,
    s: &[u8; S_B],
    pocitadlo: u64,
    text: &str,
) -> Result<String, ChybaZostavenia> {
    if !je_pseudonym(pseudonym) {
        return Err(ChybaZostavenia::Pseudonym);
    }
    if text.is_empty() || text.len() > NAJVIAC_TEXT_B {
        return Err(ChybaZostavenia::Dlzka);
    }
    let (mut kluc, nonce) = kluc_spravy(k, s);
    let mut telo = Vec::with_capacity(S_B + POCITADLO_B + text.len() + ZNACKA_B);
    telo.extend_from_slice(s);
    telo.extend_from_slice(&pocitadlo.to_be_bytes());
    telo.extend_from_slice(text.as_bytes());
    let zaciatok = pridane(pseudonym);
    let znacka = gcm(&mut kluc).zasifruj(&nonce, zaciatok.as_bytes(), &mut telo[S_B..]);
    telo.extend_from_slice(&znacka);
    Ok(format!("{zaciatok} {}", zakoduj_url(&telo)))
}

/// Rozdelí riadok na (pseudonym, telo base64url) bez kľúča – server a relé: čo prijať a kam uložiť. Presne: žiadna
/// medzera ani nový riadok navyše, dĺžka [`NAJMENEJ_SPRAVA_B`] až [`NAJVIAC_SPRAVA_B`], telo len zo znakov
/// base64url v dĺžke, ktorá sa dá dekódovať.
pub fn tvar(riadok: &str) -> Option<(&str, &str)> {
    if !(NAJMENEJ_SPRAVA_B..=NAJVIAC_SPRAVA_B).contains(&riadok.len()) || !riadok.is_ascii() {
        return None;
    }
    let (pseudonym, telo) = riadok.strip_prefix(PREDPONA)?.strip_prefix(' ')?.split_once(' ')?;
    (je_pseudonym(pseudonym)
        && telo.len() + ZACIATOK_B == riadok.len()
        && telo.len() % 4 != 1
        && telo.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some((pseudonym, telo))
}

/// Otvorí riadok OH2 kľúčom krabičky (počítač vlastníka). Pseudonym v riadku je krytý značkou.
pub fn desifruj(k: &[u8; 32], riadok: &str) -> Result<Sprava, Chyba> {
    let (pseudonym, telo) = tvar(riadok).ok_or(Chyba::Tvar)?;
    let d = dekoduj_url(telo).ok_or(Chyba::Tvar)?;
    let (s, zvysok) = d.split_first_chunk::<S_B>().ok_or(Chyba::Tvar)?;
    let (sifra, znacka) = zvysok.split_last_chunk::<ZNACKA_B>().ok_or(Chyba::Tvar)?;
    if sifra.len() <= POCITADLO_B {
        return Err(Chyba::Tvar);
    }
    let (mut kluc, nonce) = kluc_spravy(k, s);
    let mut vnutro = sifra.to_vec();
    gcm(&mut kluc)
        .desifruj(&nonce, pridane(pseudonym).as_bytes(), &mut vnutro, znacka)
        .map_err(|_| Chyba::Znacka)?;
    let (pocitadlo, text) = vnutro.split_first_chunk::<POCITADLO_B>().ok_or(Chyba::Tvar)?;
    Ok(Sprava {
        pseudonym: pseudonym.to_string(),
        pocitadlo: u64::from_be_bytes(*pocitadlo),
        text: std::str::from_utf8(text).map_err(|_| Chyba::Text)?.to_string(),
        znacka: *znacka,
    })
}

/// Počítadlo ďalšej správy: o jedno vyššie ako uložené, najmenej čas UTC v sekundách (krabička po strate uloženého
/// čísla tak nezačne odznova). Uložiť sa musí **skôr**, než správa odíde.
pub fn dalsie_pocitadlo(ulozene: u64, cas_utc: u64) -> u64 {
    ulozene.saturating_add(1).max(cas_utc)
}

#[cfg(test)]
mod skusky {
    use super::*;
    use orchidea_kryptografia::sha2::z_hex;
    use orchidea_media::json::Json;

    /// Skúšobné vzory – spoločné pre krabičku, počítač a relé; kľúč v nich je **verejný skúšobný**.
    const VZORY: &str = include_str!("../../tests/vzory/oh2.json");

    fn text(j: &Json, k: &str) -> String {
        j.kluc(k).and_then(Json::text).unwrap_or_else(|| panic!("vzor nemá {k}"))
    }

    fn bajty<const N: usize>(j: &Json, k: &str) -> [u8; N] {
        z_hex(&text(j, k)).try_into().unwrap()
    }

    fn vzory() -> (Json, [u8; 32]) {
        let j = orchidea_media::json::rozober(VZORY.as_bytes()).unwrap();
        let k = bajty(&j, "skusobny_kluc");
        (j, k)
    }

    /// **H499:** kľúč pre relé sedí s dohodnutými kontrolnými hodnotami (aj s relé).
    #[test]
    fn h499_kluc_rele() {
        use orchidea_kryptografia::{Odtlacok, sha2::Sha256};
        let (j, k) = vzory();
        assert_eq!(k, std::array::from_fn(|i| i as u8), "verejný skúšobný kľúč 00 … 1f");
        let r = kluc_rele(&k);
        let v = j.kluc("k_rele").unwrap();
        assert_eq!(r, bajty(v, "hex"));
        assert_eq!(zakoduj_url(&r), text(v, "base64url"));
        assert_eq!(Sha256::z(&r), z_hex(&text(v, "sha256")));
        // hodnoty zo zadania, nie zo súboru
        assert_eq!(zakoduj_url(&r), "-34z_SMIqTPgV-mvxe5kLgqALXmXU68Mrpdl0xfjwAo");
        assert_eq!(text(&j, "sol").as_bytes(), SOL);
    }

    /// **H499:** dobré vzory z nezávislého výpočtu – ten istý kľúč, nonce aj riadok bajt po bajte a späť ten istý
    /// text a počítadlo.
    #[test]
    fn h499_vzory_dobre() {
        let (j, k) = vzory();
        let dobre = j.kluc("dobre").unwrap().prvky();
        assert!(dobre.len() >= 4);
        let mut dlzky = Vec::new();
        for v in dobre {
            let meno = text(v, "meno");
            let (pseudonym, t, riadok) = (text(v, "pseudonym"), text(v, "text"), text(v, "riadok"));
            let (s, pocitadlo) = (bajty(v, "s"), text(v, "pocitadlo").parse().unwrap());
            assert_eq!(kluc_spravy(&k, &s), (bajty(v, "kluc_spravy"), bajty(v, "nonce")), "{meno}");
            assert_eq!(zasifruj(&k, &pseudonym, &s, pocitadlo, &t).unwrap(), riadok, "{meno}");
            let cakane =
                Sprava { pseudonym: pseudonym.clone(), pocitadlo, text: t, znacka: bajty(v, "znacka") };
            assert_eq!(desifruj(&k, &riadok), Ok(cakane), "{meno}");
            assert_eq!(super::super::tvar_spravy(&riadok).unwrap().0, pseudonym, "{meno}");
            let bajtov = v.kluc("text_bajtov").and_then(Json::cele).unwrap() as usize;
            dlzky.push((bajtov, riadok.len()));
        }
        assert!(dlzky.contains(&(1, NAJMENEJ_SPRAVA_B)), "{dlzky:?}");
        assert!(dlzky.contains(&(NAJVIAC_TEXT_B, NAJVIAC_SPRAVA_B)), "{dlzky:?}");
    }

    /// **H499:** zlé vzory – každý sa odmietne z očakávaného dôvodu; server a relé rozhodujú len podľa tvaru.
    #[test]
    fn h499_vzory_zle() {
        let (j, k) = vzory();
        let zle = j.kluc("zle").unwrap().prvky();
        assert!(zle.len() >= 10);
        for v in zle {
            let (meno, vysledok, riadok) = (text(v, "meno"), text(v, "vysledok"), text(v, "riadok"));
            let cakane = match vysledok.as_str() {
                "tvar" => Some(Chyba::Tvar),
                "znacka" => Some(Chyba::Znacka),
                "text" => Some(Chyba::Text),
                // platné správy – zopakovanie a nižšie číslo rozozná až počítač podľa už prijatých
                "opakovana" | "nizsie_cislo" => None,
                iny => panic!("{meno}: neznámy výsledok {iny}"),
            };
            assert_eq!(desifruj(&k, &riadok).err(), cakane, "{meno}");
            let tvar_ok = v.kluc("tvar_ok").and_then(Json::logicka).unwrap();
            assert_eq!(tvar(&riadok).is_some(), tvar_ok, "{meno}");
            assert_eq!(super::super::tvar_spravy(&riadok).is_some(), tvar_ok, "{meno}");
        }
    }

    /// **H499:** čo sa nedá zostaviť; iná náhodná hodnota = iný riadok; zmena ktoréhokoľvek znaku tela neprejde.
    #[test]
    fn h499_zostavenie() {
        let (_, k) = vzory();
        let p = "0123456789abcdef";
        let z = |p: &str, t: &str| zasifruj(&k, p, &[7; S_B], 1, t);
        assert_eq!(z("0123456789ABCDEF", "x"), Err(ChybaZostavenia::Pseudonym));
        assert_eq!(z("0123", "x"), Err(ChybaZostavenia::Pseudonym));
        assert_eq!(z(p, ""), Err(ChybaZostavenia::Dlzka));
        assert_eq!(z(p, &"x".repeat(NAJVIAC_TEXT_B + 1)), Err(ChybaZostavenia::Dlzka));
        for n in 1..=64 {
            let t = "y".repeat(n);
            let r = z(p, &t).unwrap();
            assert_eq!(r.len(), ZACIATOK_B + ((S_B + POCITADLO_B + n + ZNACKA_B) * 4).div_ceil(3));
            assert_eq!(desifruj(&k, &r).unwrap().text, t);
        }
        let r = z(p, "teplota=71").unwrap();
        assert_ne!(r, zasifruj(&k, p, &[8; S_B], 1, "teplota=71").unwrap());
        for i in ZACIATOK_B..r.len() {
            let mut b = r.clone().into_bytes();
            b[i] = if b[i] == b'A' { b'B' } else { b'A' };
            assert!(desifruj(&k, std::str::from_utf8(&b).unwrap()).is_err(), "znak {i}");
        }
    }

    /// **H499:** počítadlo – o jedno vyššie, najmenej čas; po strate uloženého čísla ani po posunutí hodín dozadu
    /// neklesne pod uložené.
    #[test]
    fn h499_pocitadlo() {
        assert_eq!(dalsie_pocitadlo(0, 1_798_718_400), 1_798_718_400);
        assert_eq!(dalsie_pocitadlo(1_798_718_400, 1_798_718_400), 1_798_718_401);
        assert_eq!(dalsie_pocitadlo(1_798_718_500, 100), 1_798_718_501);
        assert_eq!(dalsie_pocitadlo(u64::MAX, 5), u64::MAX);
    }
}
