//! **H430 (25. 12. 2026, vlákno D) – týždenný zoznam rádií LÝRY zo zberača** (krok R6; rozhodnutie vlastníka:
//! zoznam staníc raz týždenne, **len v domácej sieti**, nič o počúvaní von).
//!
//! ```text
//! server zberača: raz týždenne Radio Browser + kurátorský zoznam + sonda → MERANIA\_radia\RADIA-RRRR-MM-DD.TXT
//!      │ (nič sa nemaže – každý týždeň nový súbor; PC ho dostane synchronizáciou a odpovedá, keď server nebeží)
//!      │ krabička (proces 1): ziadost=radia, odtlacok_radii=<čo má>
//!      ▼ rovnaký odtlačok → prázdna odpoveď, inak celý zápis
//! krabička: /run/sklenik/radia → LÝRA pri otvorení → karta LYRA/stanice-1|2 → záložka Rádiá
//! ```
//!
//! - **Zápis** ([`do_bajtov`]): značka `ORD1` a text zoznamu v tvare `STANICE.TXT` (rozbor a overenie riadkov
//!   robí krabička balíkom `lyra-radia`; tu len značka, limit a UTF-8). Zberač bez zoznamu odpovie prázdne –
//!   krabička ostane pri zabudovanom alebo poslednom uloženom zozname.
//! - **Spätná kompatibilita:** starý zberač žiadosť nepozná → krabička sa opýta znova o 10 min (ako tematické
//!   zoznamy); stará krabička sa nepýta.
//! - **Súkromie:** v žiadosti len odtlačok; do denníka len veľkosť a odtlačok (zoznam je verejný, ale pravidlo
//!   „do denníka len počty“ platí aj tu).

/// Krabička → zberač: aký zoznam mám (pole [`POLE_ODTLACKU`]); odpoveď bajtmi – prázdna = bez zmeny alebo nič.
pub const ZIADOST: &str = "radia";
/// Pole žiadosti s odtlačkom zoznamu, ktorý krabička má (`-` = žiadny).
pub const POLE_ODTLACKU: &str = "odtlacok_radii";
/// Priečinok zoznamov v koreni meraní zberača – `MERANIA\_radia\`.
pub const PRIECINOK: &str = "_radia";
/// Predpona a prípona súboru týždenného zoznamu (`RADIA-2026-12-28.TXT`).
pub const PREDPONA: &str = "RADIA-";
pub const PRIPONA: &str = ".TXT";
/// Najväčší zoznam (≈ 500 staníc po ~ 150 B).
pub const NAJVIAC: usize = 128 << 10;

const ZNACKA: &[u8; 4] = b"ORD1";

/// Zápis zoznamu: značka a text.
pub fn do_bajtov(text: &str) -> Vec<u8> {
    let mut v = ZNACKA.to_vec();
    v.extend_from_slice(text.as_bytes());
    v
}

/// Zápis → text s overením (značka, limit, UTF-8). Chyba je pevný text bez obsahu.
pub fn z_bajtov(d: &[u8]) -> Result<String, &'static str> {
    let t = d.strip_prefix(ZNACKA.as_slice()).ok_or("zoznam rádií bez značky")?;
    if t.len() > NAJVIAC {
        return Err("zoznam rádií je väčší ako 128 KiB");
    }
    String::from_utf8(t.to_vec()).map_err(|_| "zoznam rádií nie je v kódovaní UTF-8")
}

/// Odtlačok BLAKE3 zápisu (64 šestnástkových znakov).
pub fn odtlacok(zapis: &[u8]) -> String {
    crate::domov::odtlacok(zapis)
}

/// Odpoveď zberača rozobratá krabičkou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Odpoved {
    BezZmeny,
    /// nový zoznam (text) a jeho zápis
    Novy(String, Vec<u8>),
}

/// Rozbor odpovede na [`ZIADOST`]: prázdna = bez zmeny.
pub fn rozober_odpoved(d: &[u8]) -> Result<Odpoved, &'static str> {
    if d.is_empty() {
        return Ok(Odpoved::BezZmeny);
    }
    Ok(Odpoved::Novy(z_bajtov(d)?, d.to_vec()))
}

/// Je meno súboru týždenným zoznamom (`RADIA-RRRR-MM-DD.TXT`, veľkosť písmen ľubovoľná – Windows)?
pub fn je_subor_zoznamu(meno: &str) -> bool {
    let m = meno.to_ascii_uppercase();
    let Some(datum) = m.strip_prefix(PREDPONA).and_then(|z| z.strip_suffix(PRIPONA)) else { return false };
    let b = datum.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Meno súboru zoznamu pre dátum (`2026-12-28` → `RADIA-2026-12-28.TXT`).
pub fn meno_suboru(datum: &str) -> String {
    format!("{PREDPONA}{datum}{PRIPONA}")
}

/// Najnovší týždenný zoznam v priečinku `d` (podľa dátumu v mene): (meno, dátum). Nič = `None`.
pub fn najnovsi(d: &std::path::Path) -> Option<(String, String)> {
    std::fs::read_dir(d)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|m| je_subor_zoznamu(m))
        .map(|m| {
            let datum = m[PREDPONA.len()..PREDPONA.len() + 10].to_string();
            (m, datum)
        })
        .max_by(|a, b| a.1.cmp(&b.1))
}

#[cfg(test)]
mod skusky {
    use super::*;

    #[test]
    fn zapis_rozbor_a_mena() {
        let z = do_bajtov("a|b\n");
        assert_eq!(&z[..4], b"ORD1");
        assert_eq!(z_bajtov(&z), Ok("a|b\n".to_string()));
        assert_eq!(rozober_odpoved(&[]), Ok(Odpoved::BezZmeny));
        assert_eq!(rozober_odpoved(&z), Ok(Odpoved::Novy("a|b\n".into(), z.clone())));
        for zle in [&b"XXXXa"[..], b"ORD1\xff\xfe"] {
            assert!(z_bajtov(zle).is_err());
        }
        let mut velky = b"ORD1".to_vec();
        velky.resize(4 + NAJVIAC + 1, b'a');
        assert_eq!(z_bajtov(&velky), Err("zoznam rádií je väčší ako 128 KiB"));
        assert_eq!(odtlacok(&z).len(), 64);
        assert!(je_subor_zoznamu("RADIA-2026-12-28.TXT") && je_subor_zoznamu("radia-2026-12-28.txt"));
        for zle in ["RADIA-2026-12-28.TXT.tmp", "RADIA-26-12-28.TXT", "RADIA-2026x12-28.TXT", "KRAJINY.TXT"] {
            assert!(!je_subor_zoznamu(zle), "{zle}");
        }
        assert_eq!(meno_suboru("2026-12-28"), "RADIA-2026-12-28.TXT");
    }

    #[test]
    fn najnovsi_podla_datumu() {
        let n =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        // vo WebAssembly (WASI) v pracovnom priečinku – temp_dir tam nie je
        let zaklad =
            if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() };
        let d = zaklad.join(format!("orchidea-radia-{n}"));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(najnovsi(&d), None);
        for m in [
            "RADIA-2026-12-21.TXT",
            "radia-2027-01-04.txt",
            "RADIA-2026-12-28.TXT",
            "RADIA-9999-99-99.TXT.tmp",
        ] {
            std::fs::write(d.join(m), "x").unwrap();
        }
        assert_eq!(najnovsi(&d), Some(("radia-2027-01-04.txt".into(), "2027-01-04".into())));
        let _ = std::fs::remove_dir_all(&d);
    }
}
