//! **H212 (11. 12. 2026) – verejné tematické zoznamy, krok 1: výťah z krabičky vlastníka** (rozhodnutie vlastníka
//! 11. 12. 08:28–08:30). Verejné zoznamy odporúčaní pre všetky krabičky ORCHIDEA vznikajú z tematických zoznamov
//! vlastníka na jeho serveri S3. **Výťah robí krabička vlastníka** (prepínač `vytah_verejnych_zoznamov=ano`
//! v SKLENIK.TXT, predvolene nie): raz za deň v pokoji prečíta tematické zoznamy (podľa pravidiel H206), pri každom
//! titule zistí druh, TMDB, IMDb, názov a rok a výsledok pošle zberaču:
//!
//! ```text
//! Domov (vlákno S3) ──▶ /run/sklenik/verejne-zoznamy/balik ──▶ proces 1 (po odpovedi zberača, jeho rytmom)
//!      ──(ziadost=verejne-zoznamy, obsah = balík)──▶ zberač: MERANIA\_verejne-zoznamy\<MENO>.TXT
//!                                                    (len pridá alebo prepíše tento súbor – nič nemaže)
//! ```
//!
//! - **Balík** ([`Balik`]): značka `OVZ1`, potom súbory: dĺžka mena (2 B), meno (`[A-Z0-9-]`, [`platne_meno`]),
//!   dĺžka textu (4 B, big-endian), text UTF-8. Najviac [`NAJVIAC_SUBOROV`] súborov, súbor [`NAJVIAC_SUBOR`].
//! - **Súbor zoznamu** (UTF-8, CRLF):
//!   ```text
//!   # <Nadpis> – odporúčania ORCHIDEA (výťah <dátum>, titulov N, bez id M)
//!   film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990
//!   serial | tmdb:1399 | imdb:tt0944947 | <názov> | 2011
//!   ```
//!   Chýbajúce označenie `tmdb:-` / `imdb:-`, neznámy rok `-`; znak „|“ a riadiace znaky v názve → medzera.
//! - **Spätná kompatibilita (H167 K1):** starý zberač žiadosť nepozná („chyba neznáma žiadosť“, odpoveď bez značky)
//!   → krabička to zapíše raz a ďalší pokus urobí až o hodinu; balík ostáva v `/run` do ďalšieho výťahu.
//! - **Súkromie:** do denníka a okna zberača len počty – nikdy mená zoznamov, nadpisy ani názvy titulov; `Debug` bez
//!   obsahu.

/// Krabička → zberač: balík verejných zoznamov v obsahu správy (odpoveď bajtmi `ok suborov=N zmenenych=M …`).
pub const ZIADOST: &str = "verejne-zoznamy";
/// Priečinok v koreni meraní (zberač) – `MERANIA\_verejne-zoznamy\`.
pub const PRIECINOK: &str = "_verejne-zoznamy";
/// Prípona súboru zoznamu.
pub const PRIPONA: &str = ".TXT";
/// Najviac súborov (zoznamov) v balíku.
pub const NAJVIAC_SUBOROV: usize = 64;
/// Najväčší súbor zoznamu (~ 5000 titulov po ~ 100 B).
pub const NAJVIAC_SUBOR: usize = 512 << 10;
/// Najväčší balík (rámec zberača unesie 8 MiB).
pub const NAJVIAC_BALIK: usize = 4 << 20;
/// Najdlhšie meno súboru bez prípony.
pub const NAJDLHSIE_MENO: usize = 60;

const ZNACKA: &[u8; 4] = b"OVZ1";

/// Súbor jedného zoznamu: meno bez prípony (`VIANOCE-CZ-SK`) a text. `Debug` bez obsahu a mena.
#[derive(Clone, PartialEq, Eq)]
pub struct Subor {
    pub meno: String,
    pub text: String,
}

impl std::fmt::Debug for Subor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Subor({} B, titulov {})", self.text.len(), titulov(&self.text))
    }
}

/// Balík verejných zoznamov z jedného výťahu. `Debug` len počty.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Balik {
    pub subory: Vec<Subor>,
}

impl std::fmt::Debug for Balik {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Balik({})", self.popis())
    }
}

impl Balik {
    /// Zápis na prenos: značka, potom súbory.
    pub fn do_bajtov(&self) -> Vec<u8> {
        let mut v = ZNACKA.to_vec();
        for s in &self.subory {
            v.extend_from_slice(&(s.meno.len() as u16).to_be_bytes());
            v.extend_from_slice(s.meno.as_bytes());
            v.extend_from_slice(&(s.text.len() as u32).to_be_bytes());
            v.extend_from_slice(s.text.as_bytes());
        }
        v
    }

    /// Zápis → balík s overením (značka, mená, limity, UTF-8, žiadne meno dvakrát). Chyba je pevný text bez obsahu.
    pub fn z_bajtov(d: &[u8]) -> Result<Balik, &'static str> {
        if d.len() > NAJVIAC_BALIK {
            return Err("balík je väčší ako 4 MiB");
        }
        let mut z = d.strip_prefix(ZNACKA.as_slice()).ok_or("balík bez značky")?;
        let mut subory: Vec<Subor> = Vec::new();
        while !z.is_empty() {
            if subory.len() >= NAJVIAC_SUBOROV {
                return Err("priveľa súborov");
            }
            let (dm, zv) = z.split_first_chunk::<2>().ok_or("balík je neúplný")?;
            let dm = u16::from_be_bytes(*dm) as usize;
            let meno = zv.get(..dm).ok_or("balík je neúplný")?;
            let meno =
                std::str::from_utf8(meno).ok().filter(|m| platne_meno(m)).ok_or("neplatné meno súboru")?;
            let (dt, zv) = zv[dm..].split_first_chunk::<4>().ok_or("balík je neúplný")?;
            let dt = u32::from_be_bytes(*dt) as usize;
            if dt > NAJVIAC_SUBOR {
                return Err("súbor je väčší ako 512 KiB");
            }
            let text = zv.get(..dt).ok_or("balík je neúplný")?;
            let text = String::from_utf8(text.to_vec()).map_err(|_| "súbor nie je v kódovaní UTF-8")?;
            if subory.iter().any(|s| s.meno == meno) {
                return Err("meno súboru dvakrát");
            }
            subory.push(Subor { meno: meno.to_string(), text });
            z = &zv[dt..];
        }
        Ok(Balik { subory })
    }

    /// Riadok bez mien: „súborov 3, titulov 120, bez id 4“.
    pub fn popis(&self) -> String {
        let (t, b) = self.subory.iter().fold((0, 0), |(t, b), s| (t + titulov(&s.text), b + bez_id(&s.text)));
        format!("súborov {}, titulov {t}, bez id {b}", self.subory.len())
    }
}

/// Platné meno súboru bez prípony: 1 až [`NAJDLHSIE_MENO`] znakov `A–Z`, `0–9`, `-`, nie na začiatku ani na konci
/// pomlčka (bez cesty, bez bodky – Windows aj FAT).
pub fn platne_meno(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= NAJDLHSIE_MENO
        && !m.starts_with('-')
        && !m.ends_with('-')
        && m.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
}

/// Meno súboru z mena zoznamu či kľúča pravidla („vianoce cz sk“, „Vianoce CZ/SK“ → `VIANOCE-CZ-SK`): písmená bez
/// diakritiky veľké, číslice, ostatné → jedna pomlčka; prázdne → `None`.
pub fn meno_suboru(t: &str) -> Option<String> {
    let mut m = String::new();
    for c in t.chars() {
        let z = match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' => c.to_ascii_uppercase(),
            'á' | 'ä' | 'Á' | 'Ä' => 'A',
            'č' | 'Č' => 'C',
            'ď' | 'Ď' => 'D',
            'é' | 'ě' | 'É' | 'Ě' => 'E',
            'í' | 'Í' => 'I',
            'ĺ' | 'ľ' | 'Ĺ' | 'Ľ' => 'L',
            'ň' | 'Ň' => 'N',
            'ó' | 'ô' | 'ö' | 'Ó' | 'Ô' | 'Ö' => 'O',
            'ŕ' | 'ř' | 'Ŕ' | 'Ř' => 'R',
            'š' | 'Š' => 'S',
            'ť' | 'Ť' => 'T',
            'ú' | 'ů' | 'ü' | 'Ú' | 'Ů' | 'Ü' => 'U',
            'ý' | 'Ý' => 'Y',
            'ž' | 'Ž' => 'Z',
            _ => '-',
        };
        if z == '-' && (m.is_empty() || m.ends_with('-')) {
            continue;
        }
        m.push(z);
    }
    let m: String = m.trim_end_matches('-').chars().take(NAJDLHSIE_MENO).collect();
    let m = m.trim_end_matches('-').to_string();
    platne_meno(&m).then_some(m)
}

/// Riadky titulov (nie poznámka `#`, nie prázdne).
fn riadky_titulov(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#'))
}

/// Počet titulov v texte súboru.
pub fn titulov(text: &str) -> usize {
    riadky_titulov(text).count()
}

/// Počet titulov bez TMDB aj IMDb.
pub fn bez_id(text: &str) -> usize {
    riadky_titulov(text).filter(|r| r.contains("| tmdb:- |") && r.contains("| imdb:- |")).count()
}

/// **Telo** súboru – riadky titulov bez hlavičky (dátum výťahu v hlavičke sa mení každý deň): rovnaké telo = zoznam
/// sa nezmenil a zberač súbor neprepíše.
pub fn telo(text: &str) -> Vec<&str> {
    riadky_titulov(text).collect()
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn subor(meno: &str, text: &str) -> Subor {
        Subor { meno: meno.into(), text: text.into() }
    }

    #[test]
    fn h212_balik_zapis_rozbor_a_limity() {
        let b = Balik {
            subory: vec![
                subor(
                    "VIANOCE-CZ-SK",
                    "# Vianoce CZ/SK – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 2, bez id 1)\r\n\
                     film | tmdb:771 | imdb:tt0099785 | Sám doma | 1990\r\n\
                     serial | tmdb:- | imdb:- | Vymyslený seriál | -\r\n",
                ),
                subor("ZIMA", "# Zima – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 0, bez id 0)\r\n"),
            ],
        };
        let z = b.do_bajtov();
        assert_eq!(Balik::z_bajtov(&z).unwrap(), b);
        assert_eq!(b.popis(), "súborov 2, titulov 2, bez id 1");
        assert!(!format!("{b:?}").contains("Sám") && !format!("{b:?}").contains("VIANOCE"));
        assert_eq!(Balik::z_bajtov(b"OVZ1").unwrap(), Balik::default());
        // značka, neúplné, zlé meno, dvakrát, nie UTF-8, priveľký súbor
        let zly = |meno: &str, text: &[u8]| {
            let mut v = b"OVZ1".to_vec();
            v.extend_from_slice(&(meno.len() as u16).to_be_bytes());
            v.extend_from_slice(meno.as_bytes());
            v.extend_from_slice(&(text.len() as u32).to_be_bytes());
            v.extend_from_slice(text);
            v
        };
        assert_eq!(Balik::z_bajtov(b"XVZ1"), Err("balík bez značky"));
        assert_eq!(Balik::z_bajtov(&z[..z.len() - 1]), Err("balík je neúplný"));
        for m in ["../X", "zima", "A.TXT", "-A", "", "A B"] {
            assert_eq!(Balik::z_bajtov(&zly(m, b"x")), Err("neplatné meno súboru"), "{m}");
        }
        let mut dva = zly("A", b"x");
        dva.extend_from_slice(&zly("A", b"y")[4..]);
        assert_eq!(Balik::z_bajtov(&dva), Err("meno súboru dvakrát"));
        assert_eq!(Balik::z_bajtov(&zly("A", &[0xff, 0xfe])), Err("súbor nie je v kódovaní UTF-8"));
        let mut velky = b"OVZ1\x00\x01A".to_vec();
        velky.extend_from_slice(&((NAJVIAC_SUBOR + 1) as u32).to_be_bytes());
        assert_eq!(Balik::z_bajtov(&velky), Err("súbor je väčší ako 512 KiB"));
    }

    #[test]
    fn h212_mena_suborov_a_telo() {
        assert_eq!(meno_suboru("vianoce cz sk").as_deref(), Some("VIANOCE-CZ-SK"));
        assert_eq!(meno_suboru("Vianoce CZ/SK").as_deref(), Some("VIANOCE-CZ-SK"));
        assert_eq!(meno_suboru("  Jarné prázdniny ").as_deref(), Some("JARNE-PRAZDNINY"));
        assert_eq!(meno_suboru("Veľká noc 2027").as_deref(), Some("VELKA-NOC-2027"));
        assert_eq!(meno_suboru("../..").as_deref(), None);
        assert_eq!(meno_suboru(&"a".repeat(80)).map(|m| m.len()), Some(NAJDLHSIE_MENO));
        let t1 = "# A – odporúčania ORCHIDEA (výťah 11. 12. 2026, titulov 1, bez id 0)\r\nfilm | tmdb:1 | imdb:- | X | 2000\r\n";
        let t2 = "# A – odporúčania ORCHIDEA (výťah 12. 12. 2026, titulov 1, bez id 0)\r\nfilm | tmdb:1 | imdb:- | X | 2000\r\n";
        assert_eq!(telo(t1), telo(t2), "iný dátum výťahu – to isté telo");
        assert_eq!((titulov(t1), bez_id(t1)), (1, 0));
    }
}
