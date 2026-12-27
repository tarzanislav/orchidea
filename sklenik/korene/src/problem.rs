//! **H477 (A, 27. 12. 2026) – „Nahlásiť problém“ z krabičky** (vlastník 25. 12. 21:54–22:57): kategória, text
//! človeka, voliteľne fotka z mobilu a technický výťah z čiernej skrinky. Spoločné pre krabičku (zostavenie),
//! server zberača (uloženie hlásenia z domácej siete) a PC (zloženie fotky z častí, ktoré prišli cez relé H360).
//!
//! **Cesty doručenia** (vždy len do zberača vlastníka – **nikdy na GitHub ani do dokumentov**):
//! 1. **domáca sieť** – krabička s kľúčom domácnosti (`zberac=`) pošle hlásenie zberaču šifrovane (rámec R247,
//!    žiadosť [`ZIADOST`]); zberač ho uloží do `_problemy/RRRR-MM/` ([`uloz_v_zberaci`]) – synchronizácia ho prenesie
//!    na PC vlastníka;
//! 2. **mimo domácej siete** – len so súhlasom s hláseniami chýb (H364): kanál hlásení H360 (ECIES P-256 + AES-GCM,
//!    relé) – text ako druh [`DRUH_TEXT`], fotka po častiach [`DRUH_FOTKA`] (base64); PC ich po dešifrovaní zloží
//!    ([`zloz_fotku`]) do priečinka hlásení krabičky (`_externe/RRRR-MM/<pseudonym>/FOTKA_<id>.jpg`);
//! 3. inak sa hlásenie **uloží na kľúč** (`ORCHIDEA/HLASENIA/PROBLEMY/`).
//!
//! Do denníkov ide len štruktúra (kategória, dĺžka textu, veľkosť fotky) – nikdy text ani fotka.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Kategórie (slovo v hlásení): Zvuk · Obraz · IPTV · Kinovňa · Ovládanie · Iné.
pub const KATEGORIE: [&str; 6] = ["zvuk", "obraz", "iptv", "kinovna", "ovladanie", "ine"];
/// Najdlhší text človeka (znaky) – zvyšok sa odreže.
pub const NAJVIAC_TEXT_ZNAKOV: usize = 2000;
/// Najväčšia fotka z mobilu (pred zmenšením na krabičke).
pub const NAJVIAC_FOTKA_Z_MOBILU_B: usize = 10 << 20;
/// Najväčšia zmenšená fotka v hlásení (domáca sieť a kľúč).
pub const NAJVIAC_FOTKA_B: usize = 400 << 10;
/// Najväčšia fotka cez relé (každá časť je správa – šetrí limit relé a frontu: ~16 častí).
pub const NAJVIAC_FOTKA_RELE_B: usize = 32 << 10;
/// Najviac riadkov technického výťahu.
pub const NAJVIAC_RIADKOV_VYTAHU: usize = 60;
/// Žiadosť krabičky zberaču v domácej sieti (rámec R247).
pub const ZIADOST: &str = "problem";
/// Druh hlásenia s textom (cez relé H360).
pub const DRUH_TEXT: &str = "problem";
/// Druh časti fotky (cez relé H360).
pub const DRUH_FOTKA: &str = "problem_fotka";
/// Priečinok hlásení z domácej siete v priečinku meraní zberača (synchronizuje sa na PC – začína `_`).
pub const PRIECINOK_ZBERACA: &str = "_problemy";
/// Priečinok na 2. oddiele kľúča (hlásenia, ktoré sa nedali odoslať).
pub const PRIECINOK_KLUCA: &str = "ORCHIDEA/HLASENIA/PROBLEMY";
/// Dĺžka riadku base64 fotky v časti.
pub const RIADOK_BASE64: usize = 76;

/// Je slovo platná kategória?
pub fn je_kategoria(k: &str) -> bool {
    KATEGORIE.contains(&k)
}

/// Text človeka do hlásenia: bez riadiacich znakov (okrem nového riadku), najviac [`NAJVIAC_TEXT_ZNAKOV`] znakov.
pub fn ocisti_text(t: &str) -> String {
    t.replace("\r\n", "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(NAJVIAC_TEXT_ZNAKOV)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Hlásenie na zostavenie (krabička).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hlasenie {
    pub kategoria: String,
    pub text: String,
    /// technický výťah z čiernej skrinky (už prečistený – bez titulov, adries a mien)
    pub vytah: Vec<String>,
    /// zmenšená fotka JPEG
    pub fotka: Option<Vec<u8>>,
    /// verzia systému a krabička (číslo, model) – len technické
    pub verzia: String,
    pub krabicka: String,
}

impl Hlasenie {
    /// Riadky hlásenia (text človeka po riadkoch s predponou `> `, výťah s predponou `| `).
    pub fn riadky(&self) -> Vec<String> {
        let mut r = vec![
            format!("kategoria={}", self.kategoria),
            format!("krabicka={}", self.krabicka),
            format!("verzia={}", self.verzia),
            format!("fotka={}", self.fotka.as_ref().map_or(0, Vec::len)),
            "text:".to_string(),
        ];
        r.extend(self.text.lines().map(|l| format!("> {l}")));
        r.push(format!("vytah={}", self.vytah.len()));
        r.extend(self.vytah.iter().take(NAJVIAC_RIADKOV_VYTAHU).map(|l| format!("| {l}")));
        r
    }

    /// Celý text hlásenia (domáca sieť, kľúč).
    pub fn text_hlasenia(&self) -> String {
        let mut t = String::from("ORCHIDEA hlásenie problému (H477)\n");
        for r in self.riadky() {
            t.push_str(&r);
            t.push('\n');
        }
        t
    }

    /// Riadok denníka – len štruktúra (nikdy text ani fotka).
    pub fn riadok_dennika(&self) -> String {
        format!(
            "kategória {}, text {} znakov, výťah {} riadkov, fotka {}",
            self.kategoria,
            self.text.chars().count(),
            self.vytah.len(),
            self.fotka.as_ref().map_or("nie".into(), |f| format!("{} kB", f.len().div_ceil(1024)))
        )
    }
}

/// Riadky base64 fotky (po [`RIADOK_BASE64`] znakov) – telo častí [`DRUH_FOTKA`].
pub fn riadky_fotky(jpeg: &[u8]) -> Vec<String> {
    let b = orchidea_pomocky::base64::zakoduj(jpeg);
    b.as_bytes().chunks(RIADOK_BASE64).map(|c| String::from_utf8_lossy(c).into_owned()).collect()
}

/// Bezpečná časť mena súboru (písmená, číslice, `-`, `_`; najviac 40 znakov).
pub fn bezpecne_meno(t: &str) -> String {
    let s: String = t
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    if s.is_empty() { "_".into() } else { s }
}

/// **Server zberača:** uloží hlásenie z domácej siete do `<koren>/_problemy/<mesiac>/PROBLEM_<kto>_<cas>.txt` a fotku
/// vedľa (`.jpg`). Nič neprepíše (rovnaké meno dostane `-2`, `-3` …). Vráti cestu textu.
pub fn uloz_v_zberaci(
    koren: &Path,
    mesiac: &str,
    kto: &str,
    cas: &str,
    text: &str,
    fotka: Option<&[u8]>,
) -> io::Result<PathBuf> {
    let d = koren.join(PRIECINOK_ZBERACA).join(bezpecne_meno(mesiac));
    fs::create_dir_all(&d)?;
    let zaklad = format!("PROBLEM_{}_{}", bezpecne_meno(kto), bezpecne_meno(cas));
    let mut meno = zaklad.clone();
    let mut n = 1;
    while d.join(format!("{meno}.txt")).exists() {
        n += 1;
        meno = format!("{zaklad}-{n}");
    }
    let cesta = d.join(format!("{meno}.txt"));
    fs::OpenOptions::new().write(true).create_new(true).open(&cesta)?.write_all(text.as_bytes())?;
    if let Some(f) = fotka.filter(|f| !f.is_empty()) {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(d.join(format!("{meno}.jpg")))?
            .write_all(f)?;
    }
    Ok(cesta)
}

/// Hodnota riadku `kluc=hodnota` v texte správy.
fn pole<'a>(text: &'a str, kluc: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.strip_prefix(kluc)?.strip_prefix('='))
}

/// **PC:** časť fotky z dešifrovanej správy [`DRUH_FOTKA`] pripíše do `FOTKA_<id>.b64` v priečinku krabičky a keď sú
/// všetky časti, zapíše `FOTKA_<id>.jpg` (raz – existujúci sa neprepíše; nič sa nemaže). Vráti cestu hotovej fotky.
/// Iný druh správy = `Ok(None)`.
pub fn zloz_fotku(priecinok: &Path, sprava: &str) -> io::Result<Option<PathBuf>> {
    if pole(sprava, "druh") != Some(DRUH_FOTKA) {
        return Ok(None);
    }
    let (Some(id), Some(cast)) = (pole(sprava, "id"), pole(sprava, "cast")) else { return Ok(None) };
    let id = bezpecne_meno(id);
    let Some((i, n)) =
        cast.split_once('/').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
    else {
        return Ok(None);
    };
    if i == 0 || i > n || n > 200 {
        return Ok(None);
    }
    // hlavičku tvoria známe kľúče (base64 môže končiť `=`)
    let hlavicka = ["hlasenie=", "druh=", "id=", "pseudonym=", "cas=", "cast=", "skratene="];
    let telo: String = sprava
        .lines()
        .filter(|l| !l.is_empty() && !hlavicka.iter().any(|h| l.starts_with(h)))
        .collect::<Vec<_>>()
        .concat();
    let b64 = priecinok.join(format!("FOTKA_{id}.b64"));
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&b64)?
        .write_all(format!("cast={i}/{n} {telo}\n").as_bytes())?;
    let jpg = priecinok.join(format!("FOTKA_{id}.jpg"));
    if jpg.exists() {
        return Ok(None);
    }
    let mut casti: Vec<Option<String>> = vec![None; n];
    for l in fs::read_to_string(&b64)?.lines() {
        let Some((c, t)) = l.strip_prefix("cast=").and_then(|z| z.split_once(' ')) else { continue };
        let Some((ci, cn)) = c.split_once('/') else { continue };
        if cn.parse::<usize>().ok() != Some(n) {
            continue;
        }
        if let Some(slot) = ci.parse::<usize>().ok().filter(|x| (1..=n).contains(x)).map(|x| x - 1) {
            casti[slot] = Some(t.to_string());
        }
    }
    if casti.iter().any(Option::is_none) {
        return Ok(None);
    }
    let cele: String = casti.into_iter().flatten().collect();
    let Some(data) = orchidea_pomocky::base64::dekoduj(&cele) else { return Ok(None) };
    fs::OpenOptions::new().write(true).create_new(true).open(&jpg)?.write_all(&data)?;
    Ok(Some(jpg))
}

#[cfg(test)]
mod skusky {
    use super::*;

    fn priecinok(meno: &str) -> PathBuf {
        let d =
            (if cfg!(target_family = "wasm") { std::path::PathBuf::from(".") } else { std::env::temp_dir() })
                .join(format!("korene-h477-{meno}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn h477_hlasenie_riadky_a_dennik_bez_textu() {
        let h = Hlasenie {
            kategoria: "zvuk".into(),
            text: ocisti_text("Zvuk mešká\r\npri filme\u{7}"),
            vytah: vec!["12:00:01 FILM_START kodek=hevc".into()],
            fotka: Some(vec![0xFF, 0xD8, 0, 0]),
            verzia: "2026-12-27 10:00".into(),
            krabicka: "02".into(),
        };
        assert_eq!(h.text, "Zvuk mešká\npri filme");
        let t = h.text_hlasenia();
        assert!(
            t.contains("kategoria=zvuk\n")
                && t.contains("> Zvuk mešká\n> pri filme\n")
                && t.contains("| 12:00:01")
        );
        let d = h.riadok_dennika();
        assert!(!d.contains("mešká"), "text nikdy do denníka: {d}");
        assert!(d.contains("zvuk") && d.contains("1 kB"));
        assert!(je_kategoria("kinovna") && !je_kategoria("x"));
        assert_eq!(ocisti_text(&"a".repeat(3000)).len(), NAJVIAC_TEXT_ZNAKOV);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
    fn h477_ulozenie_v_zberaci_nic_neprepise() {
        let d = priecinok("zberac");
        let a = uloz_v_zberaci(&d, "2026-12", "02 X96 (fe80::1)", "2026-12-27_10-00-00", "a", Some(b"jpg"))
            .unwrap();
        let b = uloz_v_zberaci(&d, "2026-12", "02 X96 (fe80::1)", "2026-12-27_10-00-00", "b", None).unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read_to_string(&a).unwrap(), "a");
        assert_eq!(fs::read(a.with_extension("jpg")).unwrap(), b"jpg");
        assert!(a.starts_with(d.join("_problemy/2026-12")));
        assert!(a.file_name().unwrap().to_string_lossy().starts_with("PROBLEM_02_X96__fe80__1_"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    #[cfg_attr(target_family = "wasm", ignore = "WASI – súbory v dočasnom priečinku")]
    fn h477_fotka_po_castiach_cez_rele() {
        let d = priecinok("pc");
        let jpeg: Vec<u8> = (0..5000u32).map(|i| (i * 7) as u8).collect();
        let riadky = riadky_fotky(&jpeg);
        assert!(riadky.iter().all(|r| r.len() <= RIADOK_BASE64));
        let pol = riadky.len() / 2;
        let cast = |i: usize, r: &[String]| {
            format!("hlasenie=1\ndruh={DRUH_FOTKA}\nid=ab12\ncas=x\ncast={i}/2\n{}\n", r.join("\n"))
        };
        // časti v opačnom poradí; druhé doručenie tej istej časti nič nepokazí
        assert_eq!(zloz_fotku(&d, &cast(2, &riadky[pol..])).unwrap(), None);
        assert_eq!(zloz_fotku(&d, &cast(2, &riadky[pol..])).unwrap(), None);
        let hotova = zloz_fotku(&d, &cast(1, &riadky[..pol])).unwrap().expect("fotka");
        assert_eq!(fs::read(&hotova).unwrap(), jpeg);
        assert_eq!(zloz_fotku(&d, "druh=suhrn\nid=1\n").unwrap(), None);
        let _ = fs::remove_dir_all(&d);
    }
}
