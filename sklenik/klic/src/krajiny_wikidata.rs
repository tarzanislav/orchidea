//! **H385 (D, 23. 12. 2026) – krajiny pôvodu titulov z Wikidata zabudované v systéme.** Filter Krajina v Náhodnom
//! výbere S3 (H207) dostáva krajiny zo zberača (H217, [`crate::s3_krajiny`]); krabička u používateľa zberač nemá.
//! Preto KLÍČ nesie tabuľku `data/krajiny-wikidata.bin`: filmy a seriály s číslom TMDB a ich krajiny pôvodu z
//! **Wikidata (CC0 1.0)** – tá istá cesta ako zberač (P4947/P4983, P345 → P495 → P297, pri bývalom štáte P773).
//! Vytvára ju `nastroje/krajiny_wikidata.py` v CI (`.github/workflows/udaje-krajiny.yml`, vydanie `udaje-krajiny`);
//! dátum a počty sú v hlavičke TSV vo vydaní. Z API TMDB ani z dátových súborov IMDb nič (posudok Fable H380).
//!
//! **Tvar** (malým koncom): `OKRW` | u8 verzia 1 | u16 K | K × (u8 n, n × 2 B kódu ASCII) | 3 oddiely – film podľa TMDB,
//! seriál podľa TMDB, IMDb (číslo za `tt`) – každý `u32 N | N × (varint rozdiel kľúča, varint index kombinácie)`;
//! kľúče rastú. Tabuľka sa pri prvom použití raz prejde (overenie, index po [`BLOK`] záznamoch) a ďalej sa číta
//! priamo z pamäte programu – žiadna kópia, hľadanie dekóduje najviac [`BLOK`] záznamov.

use std::sync::OnceLock;

use sklenik_korene::krajiny::{Druh, Titul};

/// Zabudovaná tabuľka (Wikidata, CC0).
pub const DATA: &[u8] = include_bytes!("../data/krajiny-wikidata.bin");
/// Index oddielu po toľkých záznamoch.
pub const BLOK: usize = 64;
const MAGIA: &[u8] = b"OKRW";
const VERZIA: u8 = 1;

/// Jeden oddiel: zoradené kľúče s indexom kombinácie.
#[derive(Debug, Default)]
struct Oddiel {
    /// počet záznamov
    n: usize,
    /// bajty záznamov oddielu
    od: usize,
    do_: usize,
    /// pre každý blok: kľúč pred blokom (súčet rozdielov) a poloha v `DATA`
    bloky: Vec<(u64, usize)>,
}

/// Tabuľka krajín nad bajtmi `d`. `Debug` len počty.
pub struct Tabulka<'a> {
    d: &'a [u8],
    kombinacie: Vec<Vec<String>>,
    oddiely: [Oddiel; 3],
}

impl std::fmt::Debug for Tabulka<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (a, b, c) = self.pocty();
        write!(
            f,
            "Tabulka krajín Wikidata (film {a}, seriál {b}, IMDb {c}, kombinácií {})",
            self.kombinacie.len()
        )
    }
}

/// LEB128 bez znamienka od polohy `p` → (hodnota, ďalšia poloha); poškodené → `None`.
fn varint(d: &[u8], mut p: usize) -> Option<(u64, usize)> {
    let mut n = 0u64;
    for s in (0..64).step_by(7) {
        let b = *d.get(p)?;
        p += 1;
        n |= u64::from(b & 0x7F).checked_shl(s)?;
        if b < 0x80 {
            return Some((n, p));
        }
    }
    None
}

fn u32_le(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(p..p + 4)?.try_into().ok()?))
}

impl<'a> Tabulka<'a> {
    /// Overí celú tabuľku (tvar, rastúce kľúče, indexy kombinácií, koniec presne) a postaví index; zlá → `None`.
    pub fn z_bajtov(d: &'a [u8]) -> Option<Tabulka<'a>> {
        if d.get(..4)? != MAGIA || *d.get(4)? != VERZIA {
            return None;
        }
        let k = usize::from(u16::from_le_bytes(d.get(5..7)?.try_into().ok()?));
        let mut p = 7;
        let mut kombinacie = Vec::with_capacity(k);
        for _ in 0..k {
            let n = usize::from(*d.get(p)?);
            let kody = d.get(p + 1..p + 1 + 2 * n)?;
            let v: Vec<String> = kody
                .chunks(2)
                .map(|c| std::str::from_utf8(c).ok().map(str::to_string))
                .collect::<Option<_>>()?;
            if n == 0 || v.iter().any(|x| !x.bytes().all(|b| b.is_ascii_uppercase())) {
                return None;
            }
            kombinacie.push(v);
            p += 1 + 2 * n;
        }
        let mut oddiely: [Oddiel; 3] = Default::default();
        for o in &mut oddiely {
            let n = usize::try_from(u32_le(d, p)?).ok()?;
            p += 4;
            o.n = n;
            o.od = p;
            o.bloky.reserve(n / BLOK + 1);
            let mut kluc = 0u64;
            for i in 0..n {
                if i % BLOK == 0 {
                    o.bloky.push((kluc, p));
                }
                let (r, q) = varint(d, p)?;
                let (c, q) = varint(d, q)?;
                if (i > 0 && r == 0) || c >= k as u64 {
                    return None;
                }
                kluc = kluc.checked_add(r)?;
                p = q;
            }
            o.do_ = p;
        }
        (p == d.len()).then_some(Tabulka { d, kombinacie, oddiely })
    }

    /// Počet záznamov: filmy, seriály (podľa TMDB), IMDb.
    pub fn pocty(&self) -> (usize, usize, usize) {
        (self.oddiely[0].n, self.oddiely[1].n, self.oddiely[2].n)
    }

    /// Kódy krajín kľúča `kluc` v oddiele `i`.
    fn hladaj(&self, i: usize, kluc: u64) -> Option<&[String]> {
        let o = &self.oddiely[i];
        // posledný blok, ktorého prvý kľúč ≤ hľadaný (prvý kľúč bloku = kľúč pred blokom + jeho prvý rozdiel)
        let b = o
            .bloky
            .partition_point(|&(pred, poloha)| varint(self.d, poloha).is_some_and(|(r, _)| pred + r <= kluc));
        let (mut k, mut p) = *o.bloky.get(b.checked_sub(1)?)?;
        for _ in 0..BLOK {
            if p >= o.do_ {
                return None;
            }
            let (r, q) = varint(self.d, p)?;
            let (c, q) = varint(self.d, q)?;
            k += r;
            p = q;
            if k == kluc {
                return self.kombinacie.get(usize::try_from(c).ok()?).map(Vec::as_slice);
            }
            if k > kluc {
                return None;
            }
        }
        None
    }

    /// Krajiny titulu: podľa TMDB (a druhu), inak podľa IMDb; nevedno → `None`.
    pub fn kody(&self, t: &Titul) -> Option<&[String]> {
        let i = match t.druh {
            Druh::Film => 0,
            Druh::Serial => 1,
        };
        t.tmdb.and_then(|n| self.hladaj(i, n)).or_else(|| {
            let c: u64 = t.imdb.as_deref()?.strip_prefix("tt")?.parse().ok()?;
            self.hladaj(2, c)
        })
    }
}

/// Zabudovaná tabuľka – overená raz pri prvom použití; poškodená (nemá nastať – skúška) → `None`.
pub fn zabudovana() -> Option<&'static Tabulka<'static>> {
    static T: OnceLock<Option<Tabulka<'static>>> = OnceLock::new();
    T.get_or_init(|| Tabulka::z_bajtov(DATA)).as_ref()
}

#[cfg(test)]
pub(crate) mod skusky {
    use super::*;

    fn vi(mut n: u64, v: &mut Vec<u8>) {
        loop {
            let x = (n & 0x7F) as u8;
            n >>= 7;
            if n == 0 {
                v.push(x);
                return;
            }
            v.push(x | 0x80);
        }
    }

    /// Tabuľka v tvare skriptu (skúšky): kombinácie a 3 oddiely (kľúč, index kombinácie) – kľúče zoradené.
    pub(crate) fn tabulka(komb: &[&[&str]], oddiely: [&[(u64, u64)]; 3]) -> Vec<u8> {
        let mut v = b"OKRW\x01".to_vec();
        v.extend_from_slice(&(komb.len() as u16).to_le_bytes());
        for k in komb {
            v.push(k.len() as u8);
            for c in *k {
                v.extend_from_slice(c.as_bytes());
            }
        }
        for o in oddiely {
            v.extend_from_slice(&(o.len() as u32).to_le_bytes());
            let mut pred = 0;
            for &(k, c) in o {
                vi(k - pred, &mut v);
                vi(c, &mut v);
                pred = k;
            }
        }
        v
    }

    fn titul(d: Druh, imdb: Option<&str>, tmdb: Option<u64>) -> Titul {
        Titul::novy(d, imdb, tmdb).unwrap()
    }

    /// Zabudovaná tabuľka (vydanie `udaje-krajiny` 23. 12. 2026): platná, dosť titulov, známe tituly (aj bývalý štát
    /// cez ISO 3166-3) a tituly verejných zoznamov (`lyra/s3/verejne`) – aspoň 3/4 s TMDB má krajinu.
    #[test]
    fn h385_zabudovana_tabulka_wikidata() {
        let t = zabudovana().expect("zabudovaná tabuľka je platná");
        let (f, s, i) = t.pocty();
        assert!(f > 200_000 && s > 50_000 && i > 250_000, "{t:?}");
        let k = |d, imdb: Option<&str>, tmdb| t.kody(&titul(d, imdb, tmdb)).map(<[String]>::to_vec);
        assert_eq!(k(Druh::Film, None, Some(15387)).unwrap(), ["CZ"], "Pelíšky");
        assert_eq!(k(Druh::Film, Some("tt0167331"), None).unwrap(), ["CZ"], "Pelíšky podľa IMDb");
        assert_eq!(k(Druh::Film, Some("tt0059527"), None).unwrap(), ["CS"], "Obchod na korze – ISO 3166-3");
        assert!(k(Druh::Serial, None, Some(1399)).unwrap().contains(&"US".to_string()));
        assert!(k(Druh::Film, None, Some(603)).unwrap().contains(&"US".to_string()));
        let priecinok = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lyra/s3/verejne");
        let (mut s_tmdb, mut nasiel) = (0, 0);
        for z in std::fs::read_dir(priecinok).unwrap().flatten() {
            for r in std::fs::read_to_string(z.path()).unwrap().lines().filter(|r| !r.starts_with('#')) {
                let p: Vec<&str> = r.split('|').map(str::trim).collect();
                let druh = match p.first() {
                    Some(&"film") => Druh::Film,
                    Some(&"serial") => Druh::Serial,
                    _ => continue,
                };
                let tmdb = p.get(1).and_then(|x| x.strip_prefix("tmdb:")).and_then(|x| x.parse().ok());
                if let Some(n) = tmdb {
                    s_tmdb += 1;
                    nasiel += usize::from(k(druh, None, Some(n)).is_some());
                }
            }
        }
        assert!(s_tmdb > 500 && nasiel * 4 >= s_tmdb * 3, "verejné zoznamy: {nasiel} z {s_tmdb}");
    }

    /// Hľadanie podľa TMDB a druhu, inak IMDb; hranice blokov; poškodené tabuľky sa odmietnu.
    #[test]
    fn h385_hladanie_a_poskodenie() {
        let filmy: Vec<(u64, u64)> = (1..=500).map(|i| (i * 3, i % 2)).collect();
        let d = tabulka(
            &[&["US"], &["CZ", "SK"]],
            [&filmy, &[(1399, 0), (70_000, 1)], &[(99_785, 1), (12_345_678, 0)]],
        );
        let t = Tabulka::z_bajtov(&d).unwrap();
        assert_eq!(t.pocty(), (500, 2, 2));
        for (k, c) in &filmy {
            let cakane: &[String] = &t.kombinacie[*c as usize];
            assert_eq!(t.kody(&titul(Druh::Film, None, Some(*k))), Some(cakane), "film {k}");
            assert_eq!(t.kody(&titul(Druh::Film, None, Some(*k + 1))), None, "film {} nie je", k + 1);
        }
        assert_eq!(t.kody(&titul(Druh::Film, None, Some(1))), None, "pred prvým");
        assert_eq!(t.kody(&titul(Druh::Film, None, Some(1501))), None, "za posledným");
        assert_eq!(t.kody(&titul(Druh::Serial, None, Some(70_000))).unwrap(), ["CZ", "SK"]);
        assert_eq!(t.kody(&titul(Druh::Serial, None, Some(3))), None, "film 3 nie je seriál");
        // IMDb, keď TMDB nevedno alebo tabuľka TMDB nemá
        assert_eq!(t.kody(&titul(Druh::Film, Some("tt0099785"), None)).unwrap(), ["CZ", "SK"]);
        assert_eq!(t.kody(&titul(Druh::Serial, Some("tt12345678"), Some(5))).unwrap(), ["US"]);
        assert_eq!(t.kody(&titul(Druh::Film, Some("tt0000001"), None)), None);
        assert!(!format!("{t:?}").contains("1399"));
        // poškodené: magia, verzia, dĺžka, nerastúci kľúč, index kombinácie, zvyšok
        assert!(Tabulka::z_bajtov(b"").is_none());
        let mut zla = d.clone();
        zla[4] = 2;
        assert!(Tabulka::z_bajtov(&zla).is_none());
        assert!(Tabulka::z_bajtov(&d[..d.len() - 1]).is_none());
        let mut navyse = d.clone();
        navyse.push(0);
        assert!(Tabulka::z_bajtov(&navyse).is_none());
        assert!(Tabulka::z_bajtov(&tabulka(&[&["US"]], [&[(5, 0), (5, 0)], &[], &[]])).is_none());
        assert!(Tabulka::z_bajtov(&tabulka(&[&["US"]], [&[(5, 1)], &[], &[]])).is_none());
        assert!(Tabulka::z_bajtov(&tabulka(&[&["us"]], [&[], &[], &[]])).is_none());
        assert!(Tabulka::z_bajtov(&tabulka(&[], [&[], &[], &[]])).is_some(), "prázdna je platná");
    }
}
