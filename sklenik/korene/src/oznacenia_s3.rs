//! **H252 (vlastník 12. 12. 2026 – „pomáhajú všetky krabičky v LAN, nič sa nepýta dvakrát“) – spoločná pamäť
//! označení S3 cez zberač.** Server S3 čísla TMDB a IMDb v zozname knižnice neposiela – každá krabička sa ich pýta
//! detailom položky (`GET /items/{id}`, H224). Krabičky s tým istým serverom S3 si výsledky delia cez zberač:
//!
//! - **Krabička → zberač** (`ziadost=oznacenia-s3`, [`ziadost_do_bajtov`]): kľúč servera S3 ([`kluc_servera`] –
//!   odtlačok adresy, **adresa nikdy nejde von**), odkiaľ už má spoločnú pamäť (`od=` bajtov súboru) a nové výsledky
//!   detailov (`id|druh|tmdb|imdb`, `-` = server S3 číslo nemá – aj to sa zdieľa, aby sa iná krabička nepýtala).
//! - **Zberač** (len server pridáva riadky; PC zrkadlo len odpovedá): súbor [`SUBOR`] v priečinku
//!   [`super::krajiny::PRIECINOK`] **len pribúda** (`kľúč|id|druh|tmdb|imdb|dátum`), odpoveď = riadky toho istého
//!   kľúča od `od=` po najviac [`NAJVIAC_BAJTOV`] a `dalej=` (ďalšia žiadosť pokračuje odtiaľ).
//! - **Oddelenie zdrojov (príprava pre vzdialené krabičky):** tento súbor má len čísla TMDB/IMDb položiek S3
//!   (vlastný server vlastníka); krajiny sú v `KRAJINY.TXT` so stĺpcom zdroja (`wikidata` CC0 / `tmdb`) – databázu
//!   pre vzdialené krabičky možno neskôr zostaviť len z riadkov `wikidata` bez TMDB.
//!
//! Do denníka len počty; `Debug` bez id.

use crate::krajiny::{Druh, platne_imdb};

/// Žiadosť krabičky.
pub const ZIADOST: &str = "oznacenia-s3";
/// Súbor spoločnej pamäte na zberači (v `MERANIA/_krajiny/`).
pub const SUBOR: &str = "OZNACENIA-S3.TXT";
/// Najviac bajtov žiadosti aj odpovede.
pub const NAJVIAC_BAJTOV: usize = 64 << 10;
/// Najviac nových výsledkov v jednej žiadosti.
pub const NAJVIAC_NOVYCH: usize = 1000;

/// Výsledok detailu položky S3: id položky, druh a čísla (oboje `None` = server S3 ich nemá).
#[derive(Clone, PartialEq, Eq)]
pub struct OznacenieS3 {
    pub id: String,
    pub druh: Druh,
    pub tmdb: Option<u64>,
    pub imdb: Option<String>,
}

impl std::fmt::Debug for OznacenieS3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "OznacenieS3({}, tmdb {}, imdb {})",
            self.druh.text(),
            self.tmdb.is_some(),
            self.imdb.is_some()
        )
    }
}

/// Platné id položky S3: 1–100 znakov bez `|`, medzier a riadiacich znakov.
pub fn platne_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 100 && !id.chars().any(|c| c == '|' || c.is_whitespace() || c.is_control())
}

/// Platný kľúč servera: 16 šestnástkových číslic.
pub fn platny_kluc(k: &str) -> bool {
    k.len() == 16 && k.bytes().all(|b| b.is_ascii_hexdigit())
}

/// **Kľúč servera S3** – odtlačok (FNV-1a, 64 bitov) adresy bez lomky na konci a bez veľkých písmen: krabičky
/// s tým istým serverom majú ten istý kľúč, adresa sa z neho nedá zistiť ani nikam nejde.
pub fn kluc_servera(adresa: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in adresa.trim().trim_end_matches('/').to_ascii_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// **H254 (kontrola súkromia):** FNV-1a z adresy v LAN sa dá preskúšať (~2^16 adries) – proces 1 pred odoslaním
/// kľúč osolí **kľúčom domácnosti** (majú ho len krabičky domácnosti, do súboru zberača sa nedostane):
/// prvých 8 bajtov BLAKE3(kľúč domácnosti ‖ „oznacenia-s3“ ‖ kľúč) šestnástkovo – stále 16 znakov.
pub fn osolene(kluc_domacnosti: &[u8; 32], kluc: &str) -> String {
    let mut d = Vec::with_capacity(32 + 12 + kluc.len());
    d.extend_from_slice(kluc_domacnosti);
    d.extend_from_slice(ZIADOST.as_bytes());
    d.extend_from_slice(kluc.as_bytes());
    crate::aktualizacia::odtlacok(&d)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

impl OznacenieS3 {
    /// Riadok `id|druh|tmdb|imdb`.
    pub fn riadok(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.id,
            self.druh.text(),
            self.tmdb.map_or("-".to_string(), |t| t.to_string()),
            self.imdb.as_deref().unwrap_or("-")
        )
    }

    /// Riadok → výsledok (prvé štyri polia); neplatný → `None`.
    pub fn z_riadku(r: &str) -> Option<OznacenieS3> {
        let mut p = r.trim().split('|');
        let id = p.next()?.trim();
        let druh = Druh::z_textu(p.next()?)?;
        let tmdb = match p.next()?.trim() {
            "-" => None,
            t => Some(t.parse::<u64>().ok().filter(|&n| n > 0)?),
        };
        let imdb = match p.next()?.trim() {
            "-" => None,
            i if platne_imdb(i) => Some(i.to_string()),
            _ => return None,
        };
        platne_id(id).then(|| OznacenieS3 { id: id.to_string(), druh, tmdb, imdb })
    }
}

/// Žiadosť krabičky.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ziadost {
    pub kluc: String,
    /// bajtov spoločného súboru, ktoré krabička už prečítala
    pub od: u64,
    pub nove: Vec<OznacenieS3>,
}

/// Žiadosť → bajty (`kluc=`, `od=`, riadky; najviac [`NAJVIAC_NOVYCH`] a [`NAJVIAC_BAJTOV`]).
pub fn ziadost_do_bajtov(z: &Ziadost) -> Vec<u8> {
    let mut t = format!("kluc={}\nod={}\n", z.kluc, z.od);
    for o in z.nove.iter().take(NAJVIAC_NOVYCH) {
        let r = o.riadok();
        if t.len() + r.len() + 1 > NAJVIAC_BAJTOV {
            break;
        }
        t += &r;
        t.push('\n');
    }
    t.into_bytes()
}

/// Bajty → žiadosť (neplatné riadky výsledkov sa vynechajú). Bez platného kľúča, väčšia ako [`NAJVIAC_BAJTOV`]
/// alebo nie UTF-8 → chyba (pevný text).
pub fn ziadost_z_bajtov(d: &[u8]) -> Result<Ziadost, &'static str> {
    if d.len() > NAJVIAC_BAJTOV {
        return Err("žiadosť je väčšia ako 64 KiB");
    }
    let t = std::str::from_utf8(d).map_err(|_| "žiadosť nie je v kódovaní UTF-8")?;
    let mut z = Ziadost::default();
    for r in t.lines() {
        if let Some(k) = r.strip_prefix("kluc=") {
            z.kluc = k.trim().to_ascii_lowercase();
        } else if let Some(o) = r.strip_prefix("od=") {
            z.od = o.trim().parse().unwrap_or(0);
        } else if let Some(o) = OznacenieS3::z_riadku(r)
            && z.nove.len() < NAJVIAC_NOVYCH
        {
            z.nove.push(o);
        }
    }
    if !platny_kluc(&z.kluc) {
        return Err("žiadosť bez platného kľúča servera S3");
    }
    Ok(z)
}

/// Odpoveď zberača: `dalej=` a riadky výsledkov kľúča.
pub fn odpoved_do_bajtov(dalej: u64, v: &[OznacenieS3]) -> Vec<u8> {
    let mut t = format!("dalej={dalej}\n");
    for o in v {
        t += &o.riadok();
        t.push('\n');
    }
    t.into_bytes()
}

/// Bajty → (`dalej`, výsledky); bez `dalej=` → `None` (iná odpoveď).
pub fn odpoved_z_bajtov(d: &[u8]) -> Option<(u64, Vec<OznacenieS3>)> {
    let t = String::from_utf8_lossy(d.get(..NAJVIAC_BAJTOV.min(d.len())).unwrap_or_default());
    let mut r = t.lines();
    let dalej = r.next()?.strip_prefix("dalej=")?.trim().parse().ok()?;
    Some((dalej, r.filter_map(OznacenieS3::z_riadku).collect()))
}

/// Riadok spoločného súboru `kľúč|id|druh|tmdb|imdb|dátum`.
pub fn riadok_suboru(kluc: &str, o: &OznacenieS3, datum: &str) -> String {
    format!("{kluc}|{}|{datum}\n", o.riadok())
}

/// Riadok spoločného súboru → (kľúč, výsledok); neplatný → `None`.
pub fn z_riadku_suboru(r: &str) -> Option<(&str, OznacenieS3)> {
    let (kluc, zvysok) = r.trim().split_once('|')?;
    platny_kluc(kluc).then_some(())?;
    Some((kluc, OznacenieS3::z_riadku(zvysok)?))
}

/// **Odpoveď z obsahu súboru** od bajtu `od`: riadky kľúča `kluc` (celé riadky, najviac ~[`NAJVIAC_BAJTOV`] − 1 KiB
/// v odpovedi) a posun, odkiaľ pokračovať. `od` za koncom alebo uprostred riadku → od začiatku nasledujúceho
/// riadku (súbor len rastie; iný súbor = od začiatku, keď je `od` väčší ako dĺžka).
pub fn odpoved_zo_suboru(obsah: &[u8], kluc: &str, od: u64) -> (u64, Vec<OznacenieS3>) {
    let mut i = if od as usize > obsah.len() { 0 } else { od as usize };
    // uprostred riadku → na začiatok ďalšieho
    if i > 0 && obsah.get(i - 1) != Some(&b'\n') {
        i = obsah[i..].iter().position(|&b| b == b'\n').map_or(obsah.len(), |p| i + p + 1);
    }
    let mut v = Vec::new();
    let mut bajtov = 16;
    while i < obsah.len() {
        let koniec = obsah[i..].iter().position(|&b| b == b'\n').map_or(obsah.len(), |p| i + p);
        if koniec == obsah.len() && obsah.last() != Some(&b'\n') {
            // posledný riadok sa ešte len zapisuje
            break;
        }
        if let Ok(r) = std::str::from_utf8(&obsah[i..koniec])
            && let Some((k, o)) = z_riadku_suboru(r)
            && k == kluc
        {
            let n = o.riadok().len() + 1;
            if bajtov + n > NAJVIAC_BAJTOV - 1024 {
                break;
            }
            bajtov += n;
            v.push(o);
        }
        i = koniec + 1;
    }
    (i.min(obsah.len()) as u64, v)
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn o(id: &str, tmdb: Option<u64>, imdb: Option<&str>) -> OznacenieS3 {
        OznacenieS3 { id: id.into(), druh: Druh::Film, tmdb, imdb: imdb.map(str::to_string) }
    }

    #[test]
    fn osolenie_kluca_domacnostou() {
        let k = kluc_servera("http://192.168.1.10:8080");
        let a = osolene(&[1; 32], &k);
        assert!(platny_kluc(&a) && a != k);
        assert_eq!(a, osolene(&[1; 32], &k), "tá istá domácnosť – ten istý kľúč");
        assert_ne!(a, osolene(&[2; 32], &k), "iná domácnosť – iný kľúč");
    }

    #[test]
    fn ziadost_a_odpoved_tam_a_spat() {
        let kluc = kluc_servera("https://S3.example:8443/");
        assert_eq!(kluc, kluc_servera("https://s3.example:8443"));
        assert!(platny_kluc(&kluc) && !kluc.contains("example"));
        let z = Ziadost {
            kluc: kluc.clone(),
            od: 1234,
            nove: vec![o("a1", Some(771), None), o("b-2", None, None)],
        };
        let b = ziadost_do_bajtov(&z);
        assert_eq!(ziadost_z_bajtov(&b).unwrap(), z);
        assert!(ziadost_z_bajtov(b"od=1\n").is_err());
        // neplatné riadky preč
        let z2 = ziadost_z_bajtov(
            format!("kluc={kluc}\nod=0\nx|film|1|-\nzle id|film|1|-\nc|film|0|-\n").as_bytes(),
        )
        .unwrap();
        assert_eq!(z2.nove, vec![o("x", Some(1), None)]);
        let odp = odpoved_do_bajtov(99, &z.nove);
        assert_eq!(odpoved_z_bajtov(&odp), Some((99, z.nove.clone())));
        assert_eq!(odpoved_z_bajtov(b"ok\n"), None);
        assert!(!format!("{z:?}").contains("a1"));
    }

    #[test]
    fn odpoved_zo_suboru_po_castiach_a_len_kluc() {
        let (k1, k2) = (kluc_servera("a"), kluc_servera("b"));
        let mut s = String::new();
        for i in 0..3000 {
            let k = if i % 3 == 0 { &k2 } else { &k1 };
            s += &riadok_suboru(k, &o(&format!("id{i}"), Some(i + 1), Some("tt0099785")), "2026-12-12");
        }
        let b = s.as_bytes();
        let mut od = 0;
        let mut spolu = Vec::new();
        for _ in 0..20 {
            let (d, v) = odpoved_zo_suboru(b, &k1, od);
            assert!(odpoved_do_bajtov(d, &v).len() <= NAJVIAC_BAJTOV);
            spolu.extend(v);
            if d == od {
                break;
            }
            od = d;
        }
        assert_eq!(od as usize, b.len());
        assert_eq!(spolu.len(), 2000);
        assert!(spolu.iter().all(|x| x.id.trim_start_matches("id").parse::<u64>().unwrap() % 3 != 0));
        // od uprostred riadku → od ďalšieho; za koncom (iný súbor) → od začiatku
        let (_, v) = odpoved_zo_suboru(b, &k2, 5);
        assert_eq!(v.first().map(|x| x.id.as_str()), Some("id3"));
        let (_, v) = odpoved_zo_suboru(b, &k2, b.len() as u64 + 10);
        assert_eq!(v.first().map(|x| x.id.as_str()), Some("id0"));
        // nedopísaný posledný riadok sa neberie
        let (d, v) = odpoved_zo_suboru(format!("{k1}|x|film|1|-|2026").as_bytes(), &k1, 0);
        assert_eq!((d, v.len()), (0, 0));
    }
}
